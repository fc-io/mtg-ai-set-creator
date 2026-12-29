//! The file tab's toolbar, body and optional sidebar.
use super::*;

impl CardTab {
    /// Says the file is gone, with a button to write it back.
    fn render_deleted_banner(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let name = self.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(colors.border_variant)
            .bg(colors.error.opacity(0.15))
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text)
            .child(format!(
                "{name} was deleted outside the app. This tab keeps its text but won't \
                 write it unless you restore the file; it follows the file again if it comes back."
            ))
            .child(div().flex_1())
            .child(
                div()
                    .id("restore-file")
                    .flex_none()
                    .px_2()
                    .py(px(1.))
                    .rounded(pt(4.))
                    .border_1()
                    .border_color(colors.border)
                    .bg(colors.element_background)
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.restore(cx)))
                    .child("Restore file"),
            )
    }
}

impl Render for CardTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.is_run() {
            self.sync_run_fields(window, cx);
        }
        let content = match self.view {
            CardView::Original => self.render_original(cx),
            CardView::Preview if self.is_run() => self.render_run_list(window, cx),
            CardView::Preview if self.is_markdown() => self.render_markdown(cx),
            CardView::Preview if self.kind() == TabKind::ArtStyle => self.render_style_preview(cx),
            CardView::Preview if self.kind() == TabKind::Keyword => self.render_keyword_preview(window, cx),
            CardView::Preview if self.kind() == TabKind::Goals => self.render_goals_preview(window, cx),
            CardView::Preview if self.play.is_some() => self.render_play_preview(cx),
            CardView::Preview if self.kind() == TabKind::Set => self.render_set_preview(window, cx),
            // A tab renamed to a file with no preview.
            CardView::Preview if !self.kind().has_preview() => {
                render_code_editor(&self.editor, self.read_only || self.unreadable.is_some(), cx).into_any_element()
            }
            CardView::Preview => self.render_preview(window, cx),
            CardView::Sheet => self.render_run_preview(window, cx),
            CardView::Toml => {
                render_code_editor(&self.editor, self.read_only || self.unreadable.is_some(), cx).into_any_element()
            }
            CardView::History => self.render_history_view(window, cx),
            CardView::Review => self.render_review_view(window, cx),
            CardView::Configure => self.render_run_config(cx),
        };
        let sidebar = self.shows_sidebar(cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.render_toolbar(cx))
            .when(self.deleted, |el| el.child(self.render_deleted_banner(cx)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(self.measure(cx))
                    .id("card-tab-body")
                    .on_drag_move(cx.listener(|_, event: &DragMoveEvent<resize::Drag>, window, cx| {
                        if *event.drag(cx) != resize::Drag::CardSidebar {
                            return;
                        }
                        let wanted = f32::from(event.bounds.right() - event.event.position.x);
                        let room = f32::from(event.bounds.size.width);
                        resize::set_shown_sidebar_width(resize::clamp_width(wanted, room, 0.), cx);
                        window.refresh();
                    }))
                    .child(div().flex_1().min_w_0().h_full().child(content))
                    .when(sidebar, |el| {
                        el.child(resize::handle(
                            "card-sidebar-handle",
                            Axis::Horizontal,
                            resize::Drag::CardSidebar,
                            |window, cx| {
                                resize::set_sidebar_width(resize::CARD_SIDEBAR_DEFAULT, cx);
                                window.dispatch_action(Box::new(crate::workspace::SaveWidths), cx);
                                window.refresh();
                            },
                            cx,
                        ))
                        .child(if let Some(deck) = self.deck().cloned() {
                            self.render_deck_sidebar(&deck, window, cx)
                        } else if self.is_card() {
                            self.render_sidebar(cx).into_any_element()
                        } else {
                            self.render_lore_sidebar(cx).into_any_element()
                        })
                    }),
            )
    }
}
