fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Shutdown Timer");
        res.set("FileDescription", "Lightweight Windows Shutdown Timer");
        res.set("CompanyName", "SoftAntler");
        res.set("LegalCopyright", "Copyright (c) 2026 SoftAntler");
        res.set("OriginalFilename", "shutdown-timer.exe");
        res.set("InternalName", "shutdown-timer");
        res.compile().expect("failed to compile Windows resources");
    }
    println!("cargo:rerun-if-changed=assets/icon.ico");
}
