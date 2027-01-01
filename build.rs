use std::{env, io, path::Path};

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=assets/fliq.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-env-changed=RC_PATH");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    // Allow the debug icon generator to bootstrap a missing ICO.
    if !Path::new("assets/fliq.ico").exists() && env::var("PROFILE").as_deref() == Ok("debug") {
        println!("cargo:warning=Run scripts/make-icon.ps1 to generate assets/fliq.ico");
        return Ok(());
    }
    println!("cargo:rerun-if-changed=installer/fliqw.manifest");
    for binary in ["fliq", "fliqw"] {
        let mut resource = winresource::WindowsResource::new();
        if binary == "fliqw" {
            resource.set_manifest_file("installer/fliqw.manifest");
            println!("cargo:rustc-link-arg-bin=fliqw=/MANIFEST:NO");
        }
        resource
            .set_icon("assets/fliq.ico")
            .set("ProductName", "fliQ")
            .set("FileDescription", "fliQ file converter")
            .set("OriginalFilename", &format!("{binary}.exe"))
            .set("InternalName", binary)
            .set("CompanyName", "fliQ contributors")
            .set(
                "LegalCopyright",
                "Copyright (c) 2026-2027 fliQ contributors",
            )
            .set("FileVersion", env!("CARGO_PKG_VERSION"))
            .set("ProductVersion", env!("CARGO_PKG_VERSION"))
            .compile_for(binary)?;
    }
    Ok(())
}
