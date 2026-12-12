//! Records what the build is for App ▸ About and `--version`
//! (`src/build_info.rs`): the release tag (`MTG_BUILD_TAG`, else the
//! release workflow's `TAG`, else none: a dev build), the git commit and
//! the build date.
//!
//! On Windows, also embeds the app icon (resources/icon/icon.ico) and version
//! info into the .exe: Explorer shows the icon, and GPUI loads icon
//! resource 1 as the window and taskbar icon. Its FileDescription, which
//! Task Manager shows, is the app's name as the build shows it, with
//! "Beta" or "Dev" (src/build_info.rs, `Channel::full_name`).
//! Follows native-forska.ai's resources/windows/build.rs.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let tag = build_info();
    // The target, not the host: cross-builds from a Mac (cargo xwin) get
    // the icon too, with llvm-rc.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        windows::embed_resources(&tag);
    }
}

/// Records the build's facts and returns its release tag ("" for dev).
fn build_info() -> String {
    use std::{env, path::PathBuf, process::Command};

    println!("cargo:rerun-if-env-changed=MTG_BUILD_TAG");
    println!("cargo:rerun-if-env-changed=TAG");
    // Only a version tag counts: TAG is a common name.
    let tag = ["MTG_BUILD_TAG", "TAG"]
        .into_iter()
        .filter_map(|name| env::var(name).ok())
        .find(|tag| tag.starts_with('v'))
        .unwrap_or_default();
    println!("cargo:rustc-env=MTG_BUILD_TAG={tag}");

    // A new commit (or checkout) changes HEAD or the branch it names.
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    for path in [".git/HEAD", ".git/refs/heads", ".git/packed-refs"] {
        if root.join(path).exists() {
            println!("cargo:rerun-if-changed={}", root.join(path).display());
        }
    }
    let commit = Command::new("git")
        .args(["rev-parse", "--short=8", "HEAD"])
        .current_dir(&root)
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .unwrap_or_default();
    println!("cargo:rustc-env=MTG_BUILD_COMMIT={commit}");

    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    println!("cargo:rustc-env=MTG_BUILD_DATE={}", civil_date(secs / 86_400));
    tag
}

/// `YYYY-MM-DD` of a day since 1970-01-01 (UTC), by Howard Hinnant's
/// `civil_from_days`, so the build script needs no date crate.
fn civil_date(days: u64) -> String {
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

mod windows {
    use std::{env, fs, path::PathBuf};

    pub fn embed_resources(tag: &str) {
        let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
        let icon = manifest_dir.join("../../resources/icon/icon.ico");
        println!("cargo:rerun-if-changed={}", icon.display());

        let version = env::var("CARGO_PKG_VERSION").unwrap();
        let numeric =
            ["MAJOR", "MINOR", "PATCH"].map(|part| env::var(format!("CARGO_PKG_VERSION_{part}")).unwrap()).join(",");
        let icon = icon.display().to_string().replace('\\', "\\\\");
        // As src/build_info.rs names the channel (a test there checks
        // script/app-name, which reads the tag the same way).
        let description = match tag {
            "" => "Card Set Creator (Dev, with AI integration)",
            tag if tag.contains('-') => "Card Set Creator (Beta, with AI integration)",
            _ => "Card Set Creator (with AI integration)",
        };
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
      VALUE "FileDescription", "{description}"
      VALUE "ProductName", "Card Set Creator (with AI integration)"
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
