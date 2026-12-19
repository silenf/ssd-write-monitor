fn main() {
    println!("cargo:rerun-if-changed=assets/icon/monitor.ico");
    println!("cargo:rerun-if-changed=docs/THIRD-PARTY-NOTICES.txt");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/icon/monitor.ico")
            .append_rc_content("101 RCDATA \"docs/THIRD-PARTY-NOTICES.txt\"")
            .set("FileDescription", "SSD Write Monitor")
            .set("ProductName", "SSD Write Monitor")
            .set("OriginalFilename", "DiskWriteGUI.exe")
            .set(
                "LegalCopyright",
                "Copyright 2026 SSD Write Monitor contributors",
            )
            .compile()
            .expect("building the Windows icon and version resources");
    }
}
