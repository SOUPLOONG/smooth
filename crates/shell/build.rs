//! Gives the program its icon, its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/smooth.ico")
        .set_manifest_file("res/smooth.manifest")
        .set("ProductName", "Smooth")
        .set("FileDescription", "Smooth Thermal 6 (local build)")
        .set("CompanyName", "Smooth contributors")
        .set("OriginalFilename", "smooth.exe")
        .set("InternalName", "smooth")
        .set("LegalCopyright", "Smooth contributors, GPL-3.0");
    if let Err(e) = r.compile() {
        // GNU windres passes the include directory through a preprocessor command
        // line. A checkout under a path with spaces is split there, even though
        // every other stage of the Rust build handles it. Retry from a staged copy
        // with a short, space-free include directory; the generated icon still
        // comes from the same checked-in resources.
        let manifest = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest dir"));
        let staged = std::env::temp_dir().join(format!("smooth-resources-{}", std::process::id()));
        let retry = std::fs::create_dir_all(staged.join("res"))
            .and_then(|_| std::fs::copy(manifest.join("res/smooth.ico"), staged.join("res/smooth.ico")))
            .and_then(|_| std::fs::copy(manifest.join("res/smooth.manifest"), staged.join("res/smooth.manifest")))
            .and_then(|_| {
                std::env::set_var("CARGO_MANIFEST_DIR", &staged);
                r.compile()
            });
        let _ = std::fs::remove_dir_all(&staged);
        if let Err(retry_error) = retry {
            // The program works without it, for those who build without the resource compiler.
            println!("cargo:warning=no icon: {e}; staged retry: {retry_error}");
        }
    }
}
