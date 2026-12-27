use std::os::windows::process::CommandExt;
use std::process::Command;
use windows_sys::Win32::System::Power::SetSuspendState;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerAction {
    Shutdown,
    Restart,
    Sleep,
    Hibernate,
}

impl PowerAction {
    pub const ALL: [PowerAction; 4] = [
        PowerAction::Shutdown,
        PowerAction::Restart,
        PowerAction::Sleep,
        PowerAction::Hibernate,
    ];
}

pub fn execute_action(action: PowerAction) -> Result<(), String> {
    match action {
        PowerAction::Shutdown => run_shutdown(&["/s", "/t", "0"]),
        PowerAction::Restart => run_shutdown(&["/r", "/t", "0"]),
        PowerAction::Hibernate => run_shutdown(&["/h"]),
        PowerAction::Sleep => {
            let ok = unsafe { SetSuspendState(0, 0, 0) };
            if ok != 0 {
                Ok(())
            } else {
                Err("SetSuspendState failed".to_string())
            }
        }
    }
}

fn run_shutdown(args: &[&str]) -> Result<(), String> {
    let status = Command::new("shutdown.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("shutdown.exe exited with {}", status))
    }
}
