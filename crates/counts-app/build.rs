fn main() {
    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icons/counts.ico");
            res.set("ProductName", "Counts");
            res.set(
                "FileDescription",
                "Counts — JJ Fruits Wholesale Accounting",
            );
            res.set("CompanyName", "Kushagra Karira (kushagrakarira.com)");
            res.set("LegalCopyright", "Copyright (C) Kushagra Karira (GPL-3.0)");
            if let Err(e) = res.compile() {
                panic!("Failed to embed Windows icon resource: {e}");
            }
        }
    }
    println!("cargo:rerun-if-changed=assets/icons/counts.ico");
    println!("cargo:rerun-if-changed=build.rs");
}
