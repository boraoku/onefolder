//! Records the short git commit for `onefolder version`. Falls back to
//! `unknown` outside a git checkout or before the first commit. On Windows
//! builds it also embeds the program's version info and manifest.

use std::path::Path;
use std::process::Command;

// No visible effect for this program (nothing here calls the version
// APIs): runs as the invoking user, and declares Windows 10 and 11 (one
// GUID covers both).
const MANIFEST: &str = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
<security>
<requestedPrivileges>
<requestedExecutionLevel level="asInvoker" uiAccess="false" />
</requestedPrivileges>
</security>
</trustInfo>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
<application>
<supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}" />
</application>
</compatibility>
</assembly>"#;

fn main() {
    let commit = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=ONEFOLDER_COMMIT={commit}");

    // Rebuild when HEAD moves. Only existing paths are watched, so a missing
    // .git does not force a rebuild every time.
    for path in [".git/HEAD", ".git/refs/heads", ".git/packed-refs"] {
        if Path::new(path).exists() {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    println!("cargo:rerun-if-changed=build.rs");

    // The target's OS, not the host's (`cfg!` here would be the host). The
    // name, version and publisher shown in Explorer and Task Manager; file
    // and product version come from the Cargo package version.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "OneFolder")
            .set("FileDescription", "OneFolder")
            .set("CompanyName", "Bora Okumusoglu")
            .set("LegalCopyright", "Copyright (c) 2026 Bora Okumusoglu")
            .set("OriginalFilename", "onefolder.exe")
            .set("InternalName", "onefolder.exe")
            .set_manifest(MANIFEST);
        res.compile()
            .expect("embed the Windows version info and manifest");
    }
}
