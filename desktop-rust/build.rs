fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon-windows.ico");
        res.set("ProductName", "Stream Any");
        res.set("FileDescription", "Stream Any Desktop (Low-Memory Rust Client)");
        res.set("LegalCopyright", "GPL-3.0");
        if let Err(err) = res.compile() {
            println!("cargo:warning=winresource skipped: {err}");
        }
    }
}
