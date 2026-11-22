//! On Windows, embeds the app icon (resources/icon/icon.ico) and version
//! info into the .exe: Explorer shows the icon, and GPUI loads icon
//! resource 1 as the window and taskbar icon. Elsewhere it does nothing.
//! Follows native-forska.ai's resources/windows/build.rs.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        windows::embed_resources();
    }
}

#[cfg(windows)]
mod windows {
    use std::{env, fs, path::PathBuf};

    pub fn embed_resources() {
        let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
        let icon = manifest_dir.join("../../resources/icon/icon.ico");
        println!("cargo:rerun-if-changed={}", icon.display());

        let version = env::var("CARGO_PKG_VERSION").unwrap();
        let numeric =
            ["MAJOR", "MINOR", "PATCH"].map(|part| env::var(format!("CARGO_PKG_VERSION_{part}")).unwrap()).join(",");
        let icon = icon.display().to_string().replace('\\', "\\\\");
        let rc = format!(
            r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numeric},0
PRODUCTVERSION {numeric},0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "fc-io"
      VALUE "FileDescription", "MTG AI Set Creator"
      VALUE "ProductName", "MTG AI Set Creator"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
        );
        let rc_path = PathBuf::from(env::var("OUT_DIR").unwrap()).join("app.rc");
        fs::write(&rc_path, rc).unwrap();
        embed_resource::compile(&rc_path, embed_resource::NONE).manifest_optional().unwrap();
    }
}
