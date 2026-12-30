fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "kiss.red Discord presence");
        res.set("FileDescription", "kiss.red Discord presence");
        res.set("CompanyName", "kiss.red");
        res.set("LegalCopyright", "kiss.red, MIT license");
        res.set("OriginalFilename", "kiss-red-presence.exe");
        res.set("InternalName", "kiss-red-presence");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed icon and file details: {e}");
        }
    }
}
