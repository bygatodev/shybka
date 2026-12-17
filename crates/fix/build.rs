fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("../../assets/icon.ico").set("ProductName", "Shybka").set("FileDescription", "Shybka: ремонт прев'ю").set("CompanyName", "gato").set("LegalCopyright", "© 2026 gato");
        // Без прав адміністратора: їх просимо окремо й лише коли справді треба.
        r.set_manifest(r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo></assembly>"#);
        if std::env::var("HOST").is_ok_and(|h| !h.contains("windows")) {
            r.set_toolkit_path("/usr/bin").set_windres_path("x86_64-w64-mingw32-windres").set_ar_path("x86_64-w64-mingw32-ar");
        }
        r.compile().expect("resources");
    }
}
