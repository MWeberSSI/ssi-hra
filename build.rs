//! Build script of SSI HRA. Updated 2026-12-08 16:30 (UTC+7).
//! Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).
//!
//! Cargo runs this small program *before* it compiles the application itself. It does two things:
//!
//! 1. **Compiles the user interface.** All screens are written in the Slint UI language (`ui/*.slint`).
//!    `slint_build` translates `ui/app.slint` (which imports `common.slint` and `charts.slint`) into Rust code
//!    that is later pulled into `src/main.rs` with `slint::include_modules!()`. The "material" style gives the
//!    standard widgets (ComboBox, LineEdit, ScrollView ...) the Google Material look.
//!    If the `.slint` code contains an error, the build stops here with the Slint compiler message.
//! 2. **Embeds Windows resources** (only when building on / for Windows): the program icon `assets/app.ico`
//!    and the version information shown in Explorer › Properties › Details (description, product name, copyright).
//!    `winresource` needs the resource compiler `windres` (from MinGW). If it is missing, the build continues
//!    and only prints a cargo warning - the exe then has no icon (see `build.ps1`, which sets up PATH / ComSpec for windres).
fn main() {
    // Step 1: translate the Slint UI into Rust. Panics (= build error) if the UI code is invalid.
    slint_build::compile_with_config("ui/app.slint", slint_build::CompilerConfiguration::new().with_style("material".into())).expect("Slint build failed");
    // Step 2: Windows only - icon and file properties of ssi-hra.exe.
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.set("FileDescription", "SSI HRA - Hazard & Risk Analysis");
        res.set("ProductName", "SSI HRA");
        res.set("LegalCopyright", "(c) 2026 System Safety, Inc. - MIT License");
        // A failing resource compiler must not break the build: report it as a warning instead.
        if let Err(e) = res.compile() { println!("cargo:warning=icon resource failed: {e}"); }
    }
}
