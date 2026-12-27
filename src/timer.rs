use chrono::{DateTime, Duration, Local, NaiveTime, TimeZone};
use std::time::Instant;

use crate::power::PowerAction;

pub const GRACE_PERIOD_SECS: u64 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeUnit {
    Mb,
    Gb,
    Tb,
}

impl SizeUnit {
    pub const ALL: [SizeUnit; 3] = [SizeUnit::Mb, SizeUnit::Gb, SizeUnit::Tb];

    pub fn label(self) -> &'static str {
        match self {
            SizeUnit::Mb => "MB",
            SizeUnit::Gb => "GB",
            SizeUnit::Tb => "TB",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeedUnit {
    MBps,
    Mbps,
}

impl SpeedUnit {
    pub const ALL: [SpeedUnit; 2] = [SpeedUnit::MBps, SpeedUnit::Mbps];

    pub fn label(self) -> &'static str {
        match self {
            SpeedUnit::MBps => "MB/s",
            SpeedUnit::Mbps => "Mb/s",
        }
    }
}

#[derive(Clone, Debug)]
pub enum TimerPhase {
    Idle,
    Counting {
        started_at: Instant,
        target_at: Instant,
        eta_local: DateTime<Local>,
    },
    Grace {
        target_at: Instant,
    },
    DryRunDone {
        action: PowerAction,
    },
    Error {
        message: String,
    },
}

impl TimerPhase {
    pub fn is_running(&self) -> bool {
        matches!(self, TimerPhase::Counting { .. } | TimerPhase::Grace { .. })
    }

    pub fn remaining_secs(&self, now: Instant) -> u64 {
        match self {
            TimerPhase::Counting { target_at, .. } | TimerPhase::Grace { target_at } => {
                if *target_at <= now {
                    0
                } else {
                    target_at.duration_since(now).as_secs_f64().ceil() as u64
                }
            }
            _ => 0,
        }
    }

    pub fn progress_fraction(&self, now: Instant) -> f32 {
        match self {
            TimerPhase::Counting {
                started_at,
                target_at,
                ..
            } => {
                let total = target_at.saturating_duration_since(*started_at).as_secs_f32();
                if total <= 0.0 {
                    return 0.0;
                }
                let remaining = target_at.saturating_duration_since(now).as_secs_f32();
                (remaining / total).clamp(0.0, 1.0)
            }
            TimerPhase::Grace { target_at } => {
                let remaining = target_at.saturating_duration_since(now).as_secs_f32();
                (remaining / GRACE_PERIOD_SECS as f32).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }
}

pub fn format_hms(total_seconds: u64) -> String {
    let hours = total_seconds / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;
    format!("{:02}:{:02}:{:02}", hours, minutes, seconds)
}

pub fn seconds_until_clock_time(hour: u32, minute: u32, now: DateTime<Local>) -> (u64, bool) {
    let target_time = NaiveTime::from_hms_opt(hour.min(23), minute.min(59), 0).unwrap_or_default();
    let today_naive = now.date_naive().and_time(target_time);
    let today_target = resolve_local_datetime(today_naive, now);
    if today_target > now {
        let diff = (today_target - now).num_seconds().max(1) as u64;
        (diff, false)
    } else {
        let tomorrow_naive = (now.date_naive() + Duration::days(1)).and_time(target_time);
        let tomorrow_target = resolve_local_datetime(tomorrow_naive, now);
        let diff = (tomorrow_target - now).num_seconds().max(1) as u64;
        (diff, true)
    }
}

fn resolve_local_datetime(naive: chrono::NaiveDateTime, fallback: DateTime<Local>) -> DateTime<Local> {
    Local
        .from_local_datetime(&naive)
        .earliest()
        .or_else(|| Local.from_local_datetime(&naive).latest())
        .unwrap_or(fallback + Duration::seconds(60))
}

pub fn calculate_download_seconds(
    size: f64,
    size_unit: SizeUnit,
    speed: f64,
    speed_unit: SpeedUnit,
    buffer_minutes: u32,
) -> Option<u64> {
    if !size.is_finite() || !speed.is_finite() || size <= 0.0 || speed <= 0.0 {
        return None;
    }
    let size_mb = match size_unit {
        SizeUnit::Mb => size,
        SizeUnit::Gb => size * 1024.0,
        SizeUnit::Tb => size * 1024.0 * 1024.0,
    };
    let speed_mb_per_sec = match speed_unit {
        SpeedUnit::MBps => speed,
        SpeedUnit::Mbps => speed / 8.0,
    };
    if speed_mb_per_sec <= 0.0 {
        return None;
    }
    let raw_secs = (size_mb / speed_mb_per_sec).ceil();
    if !raw_secs.is_finite() || raw_secs < 1.0 || raw_secs > 359_999.0 {
        return None;
    }
    let total = raw_secs as u64 + (buffer_minutes as u64 * 60);
    Some(total.min(359_999))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_over_24_hours() {
        assert_eq!(format_hms(0), "00:00:00");
        assert_eq!(format_hms(3661), "01:01:01");
        assert_eq!(format_hms(90_000), "25:00:00");
        assert_eq!(format_hms(359_999), "99:59:59");
    }

    #[test]
    fn calculates_download_duration_with_units_and_buffer() {
        let secs = calculate_download_seconds(10.0, SizeUnit::Gb, 100.0, SpeedUnit::MBps, 2);
        assert_eq!(secs, Some(103 + 120));

        let mbps = calculate_download_seconds(100.0, SizeUnit::Mb, 80.0, SpeedUnit::Mbps, 0);
        assert_eq!(mbps, Some(10));

        assert_eq!(
            calculate_download_seconds(0.0, SizeUnit::Gb, 50.0, SpeedUnit::MBps, 0),
            None
        );
    }

    #[test]
    fn schedules_today_or_tomorrow() {
        let now = Local::now();
        let (secs, _) = seconds_until_clock_time(23, 59, now);
        assert!(secs >= 1 && secs <= 86_400);
    }
}
