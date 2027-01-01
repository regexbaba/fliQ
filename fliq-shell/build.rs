use std::{env, io};

/// Explorer loads this DLL into its own process, so it has to say what it is.
fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-env-changed=RC_PATH");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    winresource::WindowsResource::new()
        .set("ProductName", "fliQ")
        .set("FileDescription", "fliQ Explorer menu")
        .set("OriginalFilename", "fliq_shell.dll")
        .set("InternalName", "fliq_shell")
        .set("CompanyName", "fliQ contributors")
        .set(
            "LegalCopyright",
            "Copyright (c) 2026-2027 fliQ contributors",
        )
        .set("FileVersion", env!("CARGO_PKG_VERSION"))
        .set("ProductVersion", env!("CARGO_PKG_VERSION"))
        .compile()
}
