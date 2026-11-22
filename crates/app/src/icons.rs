//! The icons the app draws (Lucide, bundled by `gpui-kit-assets`): the
//! components' default set (an input's clear button, a dropdown's caret)
//! plus the few the app adds, such as the search box's funnel and the
//! configure buttons' cog.

use std::borrow::Cow;

use gpui_kit::*;

gpui_kit::assets::icon_assets!(Extra, [Funnel, Pin, Lock, Columns2, Cog]);

/// The app's asset source: [`Extra`], then the components' icons.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(data) = Extra.load(path)? {
            return Ok(Some(data));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = Extra.list(path)?;
        paths.extend(gpui_kit::assets::Assets.list(path)?);
        Ok(paths)
    }
}
