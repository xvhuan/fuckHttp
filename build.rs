fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return; }
    let mut res = winres::WindowsResource::new();
    if cfg!(unix) {
        res.set_windres_path("x86_64-w64-mingw32-windres").set_ar_path("x86_64-w64-mingw32-ar");
    }
    res.set_icon("icon.ico");
    res.set("ProductName", "fuckHttp Browser Selector");
    res.set("FileDescription", "Browser selector for intercepted URLs");
    res.set("CompanyName", "iusTech.");
    res.set("LegalCopyright", "Copyright (c) 2025 iusTech.");
    println!("cargo:rerun-if-env-changed=FUCKHTTP_VERSION");
    println!("cargo:rerun-if-changed=icon.ico");
    let version = std::env::var("FUCKHTTP_VERSION").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").into());
    println!("cargo:rustc-env=FUCKHTTP_VERSION={version}");
    res.set("ProductVersion", &version);
    res.set("FileVersion", &version);
    let mut parts = version.split('.').map(|part| part.parse::<u16>().expect("invalid Windows version"));
    let number = (0..4).fold(0u64, |value, _| (value << 16) | u64::from(parts.next().unwrap_or(0)));
    res.set_version_info(winres::VersionInfo::FILEVERSION, number);
    res.set_version_info(winres::VersionInfo::PRODUCTVERSION, number);
    res.compile().unwrap();
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        let out = std::env::var("OUT_DIR").unwrap();
        println!("cargo:rustc-link-arg-bins={out}/resource.o");
    }
}
