//! The Dock icon (`resources/icon/icon-1024.png`), set at launch on macOS
//! so a bare binary (`script/run`, `cargo run`) shows it too; the `.app`
//! from `script/bundle-mac` also has it in its bundle (`AppIcon.icns`).

/// Sets the app's Dock icon. Call on the main thread once the app runs.
#[cfg(target_os = "macos")]
pub fn set() {
    use objc2::{AnyThread as _, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    const ICON: &[u8] = include_bytes!("../../../resources/icon/icon-1024.png");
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
