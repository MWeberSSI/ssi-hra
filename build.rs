fn main() {
    slint_build::compile_with_config("ui/app.slint", slint_build::CompilerConfiguration::new().with_style("material".into())).expect("Slint build failed");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.set("FileDescription", "SSI HRA - Hazard & Risk Analysis");
        res.set("ProductName", "SSI HRA");
        res.set("LegalCopyright", "(c) 2026 System Safety, Inc. - MIT License");
        if let Err(e) = res.compile() { println!("cargo:warning=icon resource failed: {e}"); }
    }
}
