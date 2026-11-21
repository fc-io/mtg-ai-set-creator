//! Exporting the set: a Cockatrice card database (`⌘⇧E`) and card images,
//! both into `<set>/export/`.

use gpui_kit::*;

use super::Workspace;

actions!(workspace, [ExportCockatrice, ExportCardImages]);

impl Workspace {
    pub(super) fn export_cockatrice(
        &mut self,
        _: &ExportCockatrice,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.write_all(cx);
        let root = self.root_path(cx);
        self.notice = Some(match card::cockatrice::export(&root, None) {
            Ok((path, skipped)) => {
                let shown = path.strip_prefix(&root).unwrap_or(&path).display();
                if skipped.is_empty() {
                    format!("Exported {shown}").into()
                } else {
                    format!("Exported {shown} ({} invalid cards skipped)", skipped.len()).into()
                }
            }
            Err(err) => format!("Export failed: {err:#}").into(),
        });
        cx.notify();
    }

    pub(super) fn export_card_images(
        &mut self,
        _: &ExportCardImages,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.write_all(cx);
        let root = self.root_path(cx);
        self.notice = Some("Rendering card images…".into());
        cx.notify();
        let task = cx.background_spawn(async move { crate::render::render_set(&root) });
        cx.spawn(async move |this, cx| {
            let notice: SharedString = match task.await {
                Ok(images) => format!(
                    "Exported {} card images to export/images and the Cockatrice database",
                    images.len()
                )
                .into(),
                Err(err) => format!("Card images failed: {err:#}").into(),
            };
            this.update(cx, |this, cx| {
                this.notice = Some(notice);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
