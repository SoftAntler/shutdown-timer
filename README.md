<div align="center">
  <img src="assets/icon.png" width="96" height="96" alt="Shutdown Timer Icon" />
  <h1>Shutdown Timer</h1>
  <p><strong>Lightweight, standalone Windows power timer written in Rust.</strong></p>
  <p>No installers, no runtime dependencies, single tiny <code>.exe</code>.</p>

  <p>
    <a href="https://softantler.github.io/shutdown-timer/"><img src="https://img.shields.io/badge/website-GitHub%20Pages-38bdf8?style=flat-square" alt="Website" /></a>
    <a href="https://github.com/SoftAntler/shutdown-timer/releases"><img src="https://img.shields.io/github/v/release/SoftAntler/shutdown-timer?style=flat-square&color=0ea5e9" alt="Release" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-10b981?style=flat-square" alt="MIT License" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-1e293b?style=flat-square" alt="Windows" />
    <img src="https://img.shields.io/badge/language-Rust-f97316?style=flat-square" alt="Rust" />
  </p>

  <br />
  <img src="assets/preview.png" width="380" alt="Shutdown Timer UI Preview" />
</div>

---

## Features / Funkcje

- **4 Power Actions / 4 akcje zasilania**: Shutdown (`Wyłącz`), Restart (`Restart`), Sleep (`Uśpij`), Hibernate (`Hibernacja`).
- **3 Timer Modes / 3 tryby pracy**:
  - **Countdown (`Odliczanie`)**: Quick presets (`15m`, `30m`, `1h`, `2h`, `4h`) and manual `HH:MM:SS` steppers (supports up to 99 hours).
  - **Schedule (`Godzina`)**: Trigger at a specific wall-clock time (`HH:MM`), automatically handling today or tomorrow.
  - **Download Calculator (`Pobieranie`)**: Estimate shutdown time from file size (`MB`, `GB`, `TB`), speed (`MB/s`, `Mb/s`), and an optional safety buffer (`+0m`, `+2m`, `+5m`, `+10m`).
- **System Tray (`Zasobnik systemowy`)**: Minimize to tray with live remaining time in tooltip, quick show/cancel menu, and zero GPU usage while hidden.
- **Safety First (`Bezpieczeństwo`)**:
  - Built-in **10-second final grace warning** with instant Abort before executing any power action.
  - **Dry Run (`Tryb testowy`)** toggle to test schedules without turning off the PC.
  - Single-instance lock (re-opening focuses the running window).
- **Bilingual UI (`PL / EN`)**: Auto-detects Windows language with instant in-app switching.

## Download / Pobieranie

Download the latest `shutdown-timer.exe` and `SHA256SUMS.txt` from the [Releases](https://github.com/SoftAntler/shutdown-timer/releases) page.

Verify the checksum in PowerShell:

```powershell
Get-FileHash .\shutdown-timer.exe -Algorithm SHA256
```

## Build from Source / Budowanie ze źródeł

Requirements: [Rust](https://rustup.rs/) (`stable-x86_64-pc-windows-msvc`).

```powershell
cargo test
cargo build --release
```

The standalone executable will be generated at:

```text
target\release\shutdown-timer.exe
```

## Code Signing / Podpisywanie certyfikatem

### Local Self-Signed Certificate

Run the included script to create a local Code Signing certificate in `Cert:\CurrentUser\My` and sign `target\release\shutdown-timer.exe`:

```powershell
.\scripts\sign.ps1
```

To trust your local self-signed binary on your own machine, import the exported `dist\SoftAntler-Dev.cer` into **Trusted Root Certification Authorities**.

### Trusted Open-Source Signing in GitHub Actions

For public releases without Windows SmartScreen warnings, you can connect a trusted Open Source code signing certificate (for example via [SignPath Foundation](https://signpath.org/) or Certum Open Source Code Signing) by adding these repository secrets:

- `SIGNING_CERT_BASE64`: Base64-encoded `.pfx` certificate
- `SIGNING_CERT_PASSWORD`: Certificate password

Tagging a commit (`git tag v1.0.0 && git push origin v1.0.0`) automatically builds, tests, optionally signs, hashes (`SHA256SUMS.txt`), and publishes the GitHub Release.

## License

Released under the [MIT License](LICENSE).
