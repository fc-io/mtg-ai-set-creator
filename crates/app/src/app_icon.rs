//! The Dock icon (`resources/icon/icon-1024.png`), set at launch on macOS
//! so a bare binary (`script/run`, `cargo run`) shows it too. The `.app`
//! from `script/bundle-mac` has its icon in its bundle (`AppIcon.icns`, a
//! dev build's with a DEV band, `AppIcon-dev.icns`), which the Dock shows
//! as it is: the app leaves that alone.

/// Sets the app's Dock icon, unless the app runs from a `.app` bundle.
/// Call on the main thread once the app runs.
#[cfg(target_os = "macos")]
pub fn set() {
    use objc2::{AnyThread as _, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    const ICON: &[u8] = include_bytes!("../../../resources/icon/icon-1024.png");
    if std::env::current_exe().is_ok_and(|exe| in_bundle(&exe)) {
        return;
    }
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(ICON);
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        return;
    };
    unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
}

#[cfg(not(target_os = "macos"))]
pub fn set() {}

/// Whether `exe` is a bundle's (`<name>.app/Contents/MacOS/<exe>`).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn in_bundle(exe: &std::path::Path) -> bool {
    let Some(macos) = exe.parent() else { return false };
    let Some(contents) = macos.parent() else { return false };
    let Some(bundle) = contents.parent() else { return false };
    macos.file_name().is_some_and(|name| name == "MacOS")
        && contents.file_name().is_some_and(|name| name == "Contents")
        && bundle.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn a_bundles_binary_is_in_a_bundle() {
        let exe = Path::new("/Users/me/Applications/Card Set Creator.app/Contents/MacOS/mtg-ai-set-creator");
        assert!(super::in_bundle(exe));
        assert!(super::in_bundle(Path::new("target/Card Set Creator (Dev).app/Contents/MacOS/mtg-ai-set-creator")));
        assert!(!super::in_bundle(Path::new("target/debug/mtg-ai-set-creator")));
        assert!(!super::in_bundle(Path::new("/tmp/Contents/MacOS/mtg-ai-set-creator")));
        assert!(!super::in_bundle(Path::new("mtg-ai-set-creator")));
    }
}
