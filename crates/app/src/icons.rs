//! The icons the app draws (Lucide, bundled by `gpui-kit-assets`): the
//! components' default set (an input's clear button, a dropdown's caret)
//! plus the few the app adds, such as the search box's funnel and the
//! configure buttons' cog, and the flag of a card flagged for review
//! ([`flag`]).

use std::borrow::Cow;

use gpui_kit::*;

gpui_kit::assets::icon_assets!(
    Extra,
    [
        Funnel,
        Clock,
        Pin,
        Lock,
        Columns2,
        Cog,
        Flag,
        MessagesSquare,
        ArrowDownWideNarrow,
        LayoutDashboard,
        Lightbulb,
        LocateFixed,
        Maximize2,
        Minimize2
    ]
);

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

/// The color of a card's review flag: One Dark's yellow.
pub const FLAG_COLOR: u32 = 0xe5c07b;

/// The flag of a card flagged for review (`card::flags`), as the file
/// tree, the tabs, the overview and the card sidebar mark it.
pub fn flag(size: Pixels) -> Svg {
    svg().path(gpui_kit::assets::IconName::Flag.path()).flex_none().size(size).text_color(rgb(FLAG_COLOR))
}
