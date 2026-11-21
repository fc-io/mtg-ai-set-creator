//! API keys for the art backends: the environment, else the Keychain,
//! else the old keys file ([`crate::settings::secrets`]). An app started
//! from Finder or the Dock doesn't get what `~/.zshrc` exports, so keys set
//! in the Settings tab work however the app is started. Values are never
//! logged.

pub use crate::settings::secrets::get;
