//! Drawing the Settings tab: a column of sections, each row a label with
//! its help on the left and its control on the right, and a note under
//! any value an environment variable overrides.

use crate::zoom::pt;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{SettingsEvent, SettingsView};
use crate::agent::models::{Available, Engine, Model};
use crate::settings::detect::Found;
use crate::settings::secrets::{KeySource, Secret};
use crate::settings::{self, Key, Kind, Section, Source};
use crate::theme;

const OK: u32 = 0xa1c181;
const WARN: u32 = 0xdec184;

impl SettingsView {
    fn row(&self, key: Key, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let resolved = settings::resolve(key);
        let in_file = settings::current().get(key).is_some();
        let control = self.control(key, cx);
        let reset = in_file.then(|| {
            Button::new(SharedString::from(format!("reset-{}", key.env())))
                .label("Reset")
                .ghost()
                .xsmall()
                .on_click(cx.listener(move |this, _, _, cx| this.write(key, "", cx)))
        });
        let overridden = (resolved.source == Source::Env).then(|| {
            div().text_size(theme::TEXT_UI_SM_SIZE).text_color(rgb(WARN)).child(format!(
                "Overridden by {}={} (environment)",
                key.env(),
                resolved.value
            ))
        });
        div()
            .flex()
            .flex_row()
            .items_start()
            .gap_6()
            .py_3()
            .border_b_1()
            .border_color(colors.border_variant)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child(key.label()))
                    .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(key.help()))
                    .children(overridden),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .w(pt(340.))
                    .flex_none()
                    .children(reset)
                    .child(control),
            )
            .into_any_element()
    }

    fn control(&self, key: Key, cx: &mut Context<Self>) -> AnyElement {
        let value = settings::current().get(key).unwrap_or(key.default()).to_string();
        let id = SharedString::from(format!("setting-{}", key.env()));
        let this = cx.entity().downgrade();
        match key.kind() {
            Kind::Choice(choices) => {
                let label = choices
                    .iter()
                    .find(|choice| choice.value == value)
                    .map(|choice| choice.label)
                    .unwrap_or(value.as_str())
                    .to_string();
                Button::new(id)
                    .label(label)
                    .outline()
                    .small()
                    .dropdown_caret(true)
                    .dropdown_menu(move |mut menu, _, _| {
                        for choice in choices {
                            let this = this.clone();
                            menu = menu.item(crate::dropdown::choice(choice.label, choice.value == value).on_click(
                                move |_, _, cx| {
                                    this.update(cx, |this, cx| this.write(key, choice.value, cx)).ok();
                                },
                            ));
                        }
                        menu
                    })
                    .into_any_element()
            }
            Kind::Bool => Switch::new(id)
                .checked(settings::parse_bool(&value))
                .on_click(move |on: &bool, _, cx| {
                    let on = *on;
                    this.update(cx, |this, cx| this.write(key, if on { "true" } else { "false" }, cx)).ok();
                })
                .into_any_element(),
            Kind::Number { min, max } => {
                let n: u32 = value.parse().unwrap_or(min);
                let step = |label: &'static str, to: u32, cx: &mut Context<Self>| {
                    Button::new(SharedString::from(format!("{}-{label}", key.env())))
                        .label(label)
                        .outline()
                        .small()
                        .disabled(to == n)
                        .on_click(cx.listener(move |this, _, _, cx| this.write(key, &to.to_string(), cx)))
                };
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(step("−", n.saturating_sub(1).max(min), cx))
                    .child(div().w(pt(32.)).text_center().text_size(theme::TEXT_UI_SIZE).child(n.to_string()))
                    .child(step("+", (n + 1).min(max), cx))
                    .into_any_element()
            }
            Kind::Model(engine) => self.model_control(key, engine, &value, cx),
            Kind::Effort => self.effort_control(key, &value, cx),
            Kind::Text | Kind::Path => match self.input(key) {
                Some(input) => div().w(pt(260.)).child(Input::new(input).small()).into_any_element(),
                None => div().into_any_element(),
            },
        }
    }

    /// A model row: a dropdown of the backend's models ("Default" first
    /// for Codex) and "Custom…", which shows a field for any model id; so
    /// does a value the list doesn't have.
    fn model_control(&self, key: Key, engine: Engine, value: &str, cx: &mut Context<Self>) -> AnyElement {
        let list: Vec<Model> = self
            .models
            .as_ref()
            .map(|models| models.models(engine).to_vec())
            .filter(|list| !list.is_empty())
            .unwrap_or_else(|| {
                Available::fallback(engine == Engine::Codex, engine == Engine::Claude).models(engine).to_vec()
            });
        let default = self.models.as_ref().and_then(|models| models.default_model(engine)).map(str::to_string);
        let entries: Vec<(String, String)> = crate::agent::models::entries(engine, &list, default.as_deref())
            .into_iter()
            .map(|model| (model.id, model.label))
            .collect();
        // The default model by name is the default entry.
        let value = if engine == Engine::Codex && Some(value) == default.as_deref() { "" } else { value };
        let known = entries.iter().find(|(id, _)| id == value).map(|(_, label)| label.clone());
        let custom = self.custom_models.contains(&key) || known.is_none();
        let label = match (&known, custom) {
            (Some(label), false) => label.clone(),
            _ => "Custom…".to_string(),
        };
        let this = cx.entity().downgrade();
        let current = value.to_string();
        let button = Button::new(SharedString::from(format!("setting-{}", key.env())))
            .label(label)
            .outline()
            .small()
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for (id, label) in &entries {
                    let (this, id) = (this.clone(), id.clone());
                    let checked = !custom && id == current;
                    menu = menu.item(crate::dropdown::choice(label.clone(), checked).on_click(move |_, _, cx| {
                        this.update(cx, |this, cx| this.write(key, &id, cx)).ok();
                    }));
                }
                let this = this.clone();
                menu.separator()
                    .item(crate::dropdown::choice("Custom…", custom).on_click(move |_, _, cx| {
                        this.update(cx, |this, cx| {
                            this.custom_models.insert(key);
                            cx.notify();
                        })
                        .ok();
                    }))
                    .max_h(px(420.))
                    .scrollable(true)
            });
        let field = custom.then(|| self.input(key).map(|input| div().w(pt(200.)).child(Input::new(input).small())));
        div().flex().flex_row().items_center().gap_2().children(field.flatten()).child(button).into_any_element()
    }

    /// The reasoning effort row: "Default" (with Codex's as the value it
    /// is: its config's, else xhigh) and each effort.
    fn effort_control(&self, key: Key, value: &str, cx: &mut Context<Self>) -> AnyElement {
        use crate::agent::models::{CODEX_EFFORT, EFFORTS, valid_effort};
        let default = match self.models.as_ref().and_then(|models| models.codex_effort.as_deref()) {
            Some(effort) => format!("Default (Codex: {effort}, from its config)"),
            None => format!("Default (Codex: {CODEX_EFFORT})"),
        };
        let current = valid_effort(value);
        let label = if current.is_empty() { default.clone() } else { current.clone() };
        let this = cx.entity().downgrade();
        Button::new(SharedString::from(format!("setting-{}", key.env())))
            .label(label)
            .outline()
            .small()
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for (effort, label) in std::iter::once(("", default.as_str())).chain(EFFORTS.map(|e| (e, e))) {
                    let this = this.clone();
                    let item = crate::dropdown::choice(label.to_string(), effort == current);
                    menu = menu.item(item.on_click(move |_, _, cx| {
                        this.update(cx, |this, cx| this.write(key, effort, cx)).ok();
                    }));
                }
                menu
            })
            .into_any_element()
    }

    fn found_line(found: Option<&Found>, checking: bool, cx: &App) -> AnyElement {
        let colors = theme::colors(cx);
        let (color, mark, text) = match found {
            Some(found) if found.ok => (rgb(OK).into(), "✓", found.text.clone()),
            Some(found) => (colors.text_muted, "–", found.text.clone()),
            None => (colors.text_placeholder, "…", if checking { "Checking…".into() } else { String::new() }),
        };
        div()
            .flex()
            .flex_row()
            .gap_2()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(color)
            .child(mark)
            .child(text)
            .into_any_element()
    }

    /// The section's "in use" line and what was found.
    fn section_status(&self, section: Section, cx: &mut Context<Self>) -> Option<AnyElement> {
        let colors = theme::colors(cx);
        let (in_use, lines): (Option<SharedString>, Vec<Option<&Found>>) = match section {
            Section::Agent => (
                cx.try_global::<crate::agent::AgentBackendName>().map(|name| name.0.clone()),
                vec![self.report.codex.as_ref(), self.report.claude.as_ref()],
            ),
            Section::Art => (
                cx.try_global::<crate::card_tab::ArtBackendName>().map(|name| name.0.clone()),
                vec![self.report.codex.as_ref(), self.report.mflux.as_ref()],
            ),
            Section::GitHub => return Some(self.github_status(cx)),
            Section::Updates => return Some(Self::updates_status(cx)),
            _ => return None,
        };
        let checking = self.checking;
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .py_2()
                .children(in_use.map(|name| {
                    div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child(format!("In use: {name}"))
                }))
                .children(lines.into_iter().map(|found| Self::found_line(found, checking, cx)))
                .child(
                    div()
                        .id(SharedString::from(format!("ai-prompts-link-{}", section.title())))
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.border_focused)
                        .cursor_pointer()
                        .hover(|el| el.underline())
                        .child("The prompts the app sends: Help ▸ AI Prompts")
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::OpenAiPrompts))),
                )
                .into_any_element(),
        )
    }

    /// Whether this app updates itself ([`crate::updates`]).
    fn updates_status(cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let line = match crate::updates::mode() {
            Ok(crate::updates::Mode::Notify(_, crate::updates::CopyKind::Portable)) => {
                "This copy wasn't installed by the installer (the zip, the .dmg or the tarball), so it doesn't \
                 update itself: the status bar says when a new version is out, with a link to the installer."
                    .to_string()
            }
            Ok(crate::updates::Mode::Notify(_, crate::updates::CopyKind::Package)) => {
                "Installed as a .deb or .rpm package: updates come through your package manager (apt, dnf, \
                 zypper). The status bar says when a new version is out, with a link to its package."
                    .to_string()
            }
            Err(crate::updates::Off::NotYet) => {
                "Automatic updates aren't on in this build yet (they are in the beta releases); install a newer \
                 release by hand."
                    .to_string()
            }
            Err(crate::updates::Off::NotInstalled) => {
                "This copy wasn't installed by the installer (a dev build, or cargo run), so it doesn't update \
                 itself or look for updates."
                    .to_string()
            }
            Err(crate::updates::Off::PackageManager) => {
                "Installed as a .deb or .rpm package: updates come through your package manager (apt, dnf, \
                 zypper) when you install a newer package."
                    .to_string()
            }
            Ok(crate::updates::Mode::Install(_)) => crate::updates::describe(cx),
        };
        div().py_2().text_size(theme::TEXT_UI_SIZE).text_color(colors.text_muted).child(line).into_any_element()
    }

    /// Who is signed in to GitHub, and the buttons to sign in or out.
    fn github_status(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let account = crate::github::account::get(cx);
        let (line, color): (String, Hsla) = match (&account.error, account.signed_in) {
            (Some(err), true) => (format!("Signed in, but GitHub didn't answer: {err}"), rgb(WARN).into()),
            (_, true) => (format!("Signed in as {}", account.label()), rgb(OK).into()),
            (_, false) => ("Not signed in".into(), colors.text_muted),
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .py_2()
            .child(div().flex_1().text_size(theme::TEXT_UI_SIZE).text_color(color).child(line))
            .child(
                Button::new("github-sign-in")
                    .label(if account.signed_in { "Switch Account…" } else { "Sign In…" })
                    .outline()
                    .small()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::GitHubSignIn))),
            )
            .when(account.signed_in, |el| {
                el.child(
                    Button::new("github-sign-out")
                        .label("Sign Out")
                        .ghost()
                        .small()
                        .on_click(cx.listener(|_, _, _, cx| crate::github::account::sign_out(cx))),
                )
            })
            .into_any_element()
    }

    fn secret_row(&self, secret: Secret, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let (text, color) = match self.status(secret) {
            None => ("…".to_string(), colors.text_placeholder),
            Some(None) => ("not set".to_string(), colors.text_muted),
            Some(Some(KeySource::Store)) => ("set ✓".to_string(), rgb(OK).into()),
            Some(Some(KeySource::KeysFile)) => ("set ✓ (in keys.env)".to_string(), rgb(OK).into()),
            Some(Some(KeySource::Env)) => (format!("set ✓ by {} (environment)", secret.env()), rgb(WARN).into()),
        };
        let stored = matches!(self.status(secret), Some(Some(KeySource::Store | KeySource::KeysFile)));
        let input = self.secret_input(secret);
        div()
            .flex()
            .flex_row()
            .items_start()
            .gap_6()
            .py_3()
            .border_b_1()
            .border_color(colors.border_variant)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap_0p5()
                    .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child(secret.label()))
                    .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(color).child(text)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .w(pt(340.))
                    .flex_none()
                    .children(input.map(|input| div().w(pt(170.)).child(Input::new(&input).small())))
                    .child(
                        Button::new(SharedString::from(format!("save-{}", secret.env())))
                            .label(if stored { "Replace" } else { "Save" })
                            .outline()
                            .small()
                            .on_click(cx.listener(move |this, _, window, cx| this.save_secret(secret, window, cx))),
                    )
                    .when(stored, |el| {
                        el.child(
                            Button::new(SharedString::from(format!("clear-{}", secret.env())))
                                .label("Clear")
                                .ghost()
                                .small()
                                .on_click(cx.listener(move |this, _, _, cx| this.store_secret(secret, None, cx))),
                        )
                    }),
            )
            .into_any_element()
    }

    fn section(&self, section: Section, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let mut rows: Vec<AnyElement> = Vec::new();
        for key in Key::ALL.into_iter().filter(|key| key.section() == section) {
            rows.push(self.row(key, cx));
            if key == Key::ArtBackend {
                for secret in Secret::ALL {
                    rows.push(self.secret_row(secret, cx));
                }
            }
        }
        div()
            .flex()
            .flex_col()
            .pt_6()
            .child(
                div()
                    .pb_1()
                    .border_b_1()
                    .border_color(colors.border)
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .child(section.title().to_uppercase()),
            )
            .children(self.section_status(section, cx))
            .children(rows)
            .into_any_element()
    }
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let file = settings::settings_file().map(|path| path.display().to_string()).unwrap_or_default();
        let parse_error = settings::current()
            .error
            .clone()
            .map(|err| format!("settings.toml isn't valid TOML, so it is ignored: {err}"));
        let errors: Vec<String> = parse_error.into_iter().chain(self.error.clone()).collect();
        let sections: Vec<AnyElement> = Section::ALL.into_iter().map(|section| self.section(section, cx)).collect();
        div().id("settings").size_full().overflow_y_scroll().bg(colors.editor_background).child(
            div()
                .flex()
                .flex_col()
                .max_w(pt(820.))
                .mx_auto()
                .px_8()
                .py_6()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .child(div().flex_1().text_xl().text_color(colors.text).child("Settings"))
                        .child(
                            Button::new("settings-check")
                                .label(if self.checking { "Checking…" } else { "Check Again" })
                                .ghost()
                                .small()
                                .on_click(cx.listener(|this, _, _, cx| this.check(cx))),
                        )
                        .child(
                            Button::new("settings-open-toml")
                                .label("Open settings.toml")
                                .outline()
                                .small()
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::OpenToml))),
                        ),
                )
                .child(
                    div()
                        .pt_1()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_placeholder)
                        .child(format!("{file} · an MTG_* environment variable overrides its setting")),
                )
                .children(
                    errors.into_iter().map(|error| {
                        div().pt_2().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.error).child(error)
                    }),
                )
                .children(sections),
        )
    }
}
