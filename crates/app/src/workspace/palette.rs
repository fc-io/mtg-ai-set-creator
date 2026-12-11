//! The pickers over the window ([`crate::palette`]): the command palette
//! (`⌘⇧P`), which runs any command of [`crate::commands::COMMANDS`] that
//! applies to the active tab, and "Go to File or Card" (`⌘T`), which opens
//! any card (by name, type or rules), art image or other file of the set.
//! Also the actions only the palette (and the card sidebar) had a button
//! for: the card's commands and the agent's quick prompts, run on the
//! active card tab.

use crate::card_tab::sidebar::AGENT_PROMPTS;
use crate::commands::{self, COMMANDS, History};
use crate::palette::{Palette, PaletteEvent, PaletteItem};

use super::*;

actions!(
    workspace,
    [
        ToggleCommandPalette,
        GoToFile,
        DuplicateCard,
        RenameCard,
        ArchiveCard,
        ExportCardImage,
        GenerateCardArt,
        AddArtVersion,
        SuggestMissingFields,
        SuggestName,
        SuggestTypeLine,
        SuggestRulesText,
        SuggestFlavorText,
        SuggestRarity,
        SuggestManaCost,
        SuggestPowerToughness,
        SuggestLoyalty,
        SuggestDefense,
        AgentFixLints,
        AgentWriteFlavorText,
        AgentSuggestArtPrompt,
        AgentArtPromptAndArt,
        AgentBalanceCheck,
        AgentMakeVariant,
        FillSkeletonGaps,
    ]
);

/// What the open picker's rows stand for.
pub(super) enum PaletteKind {
    /// Indices into [`COMMANDS`].
    Commands(Vec<usize>),
    Files(Vec<PathBuf>),
    /// New Print Run… asking which template.
    NewRun(Vec<super::print_runs::NewRun>),
    /// New Boosters… asking which type.
    NewBoosters(Vec<card::print_run::Kind>),
    /// New Lore Page… asking which template.
    NewLore(Vec<card::lore::Template>),
    /// A print run or booster tab's card picker (Replace with…, Add a card…).
    Cards(WeakEntity<CardTab>, crate::card_tab::CardPick, Vec<String>),
    /// Flag for Review… asking for a note on these card files (the first
    /// comment of each one's thread).
    FlagNote(Vec<PathBuf>),
    /// New Creature Type… asking for the type's name.
    NewCreatureType,
}

pub(super) struct OpenPalette {
    pub view: Entity<Palette>,
    kind: PaletteKind,
}

/// How much more a recently run command weighs than a match's letters.
const RECENT_WEIGHT: i32 = 6;

impl Workspace {
    pub(super) fn toggle_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.palette, Some(OpenPalette { kind: PaletteKind::Commands(_), .. })) {
            self.close_palette(window, cx);
            return;
        }
        let state = self.menu_state(cx);
        let history = History::load();
        let commands: Vec<usize> = (0..COMMANDS.len()).filter(|&ix| COMMANDS[ix].applies(&state)).collect();
        let items = commands
            .iter()
            .map(|&ix| {
                let command = &COMMANDS[ix];
                let (context, _) = command.name.split_once(": ").unwrap_or_default();
                PaletteItem {
                    label: command.name.to_string(),
                    detail: String::new(),
                    keys: commands::keys_for(&*(command.action)(), cx),
                    extra: context.to_string(),
                    boost: history.recency(command.name) as i32 * RECENT_WEIGHT,
                    aliases: Vec::new(),
                }
            })
            .collect();
        let view = cx.new(|cx| Palette::new("Run a command…", "No command matches", items, window, cx));
        self.show_palette(view, PaletteKind::Commands(commands), window, cx);
    }

    pub(super) fn toggle_go_to_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.palette, Some(OpenPalette { kind: PaletteKind::Files(_), .. })) {
            self.close_palette(window, cx);
            return;
        }
        self.write_all(cx);
        let root = self.root(cx);
        // The card filter's hidden cards are left out.
        let state = self.filters.read(cx);
        let hidden = self.search.hidden_cards(state.filter());
        let placeholder = if hidden.is_empty() {
            "Go to a card or file…".to_string()
        } else {
            let (shown, total) = state.counts();
            format!("Go to a card or file… ({shown} of {total} cards: filtered)")
        };
        let (paths, items) = go_to_items(&root, &hidden, &self.project.read(cx).set);
        let view = cx.new(|cx| Palette::new(placeholder, "No card or file matches", items, window, cx));
        self.show_palette(view, PaletteKind::Files(paths), window, cx);
    }

    pub(super) fn show_palette(
        &mut self,
        view: Entity<Palette>,
        kind: PaletteKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.switcher = None;
        self._subscriptions.push(cx.subscribe_in(&view, window, |this, _, event: &PaletteEvent, window, cx| {
            let Some(open) = this.palette.take() else { return };
            this.focus_handle.focus(window, cx);
            match (event, &open.kind) {
                (PaletteEvent::Text(note), PaletteKind::FlagNote(paths)) => {
                    this.set_flags(paths, Some(note), window, cx)
                }
                (PaletteEvent::Text(name), PaletteKind::NewCreatureType) => this.create_creature_type(name, window, cx),
                _ => {}
            }
            if let PaletteEvent::Confirm(ix) = event {
                match open.kind {
                    PaletteKind::Commands(commands) => {
                        let command = &COMMANDS[commands[*ix]];
                        let mut history = History::load();
                        history.touch(command.name);
                        history.save();
                        window.dispatch_action((command.action)(), cx);
                    }
                    PaletteKind::Files(paths) => this.open_path(paths[*ix].clone(), window, cx),
                    PaletteKind::NewRun(choices) => this.create_run(choices[*ix], window, cx),
                    PaletteKind::NewBoosters(kinds) => this.create_boosters(kinds[*ix], window, cx),
                    PaletteKind::NewLore(templates) => this.create_lore_page(templates[*ix], window, cx),
                    PaletteKind::Cards(tab, pick, names) => {
                        if let Some(tab) = tab.upgrade() {
                            tab.update(cx, |tab, cx| tab.pick_card(pick, &names[*ix], window, cx));
                        }
                    }
                    PaletteKind::FlagNote(_) | PaletteKind::NewCreatureType => {}
                }
            }
            cx.notify();
        }));
        self.palette = Some(OpenPalette { view, kind });
        cx.notify();
    }

    fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// The active card tab, if it shows a card file, for its commands.
    fn active_card(&self, cx: &App) -> Option<Entity<CardTab>> {
        self.active_card_tab().filter(|tab| tab.read(cx).is_card()).cloned()
    }

    /// Runs `command` on the active card, as its sidebar would.
    pub(super) fn on_active_card(&mut self, command: CardCommand, window: &mut Window, cx: &mut Context<Self>) {
        match self.active_card(cx) {
            Some(tab) => self.run_card_command(tab, &command, window, cx),
            None => {
                self.notice = Some("Open a card first".into());
                cx.notify();
            }
        }
    }

    /// Hooks this file's actions up to the workspace's element.
    pub(super) fn palette_actions(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        fn ask(ix: usize) -> CardCommand {
            CardCommand::Ask(AGENT_PROMPTS[ix].1)
        }
        use card::fresh::FreshField::*;
        fn fresh(field: card::fresh::FreshField) -> CardCommand {
            CardCommand::SuggestFresh(field)
        }
        el.on_action(cx.listener(|this, _: &ToggleCommandPalette, w, cx| this.toggle_command_palette(w, cx)))
            .on_action(cx.listener(|this, _: &GoToFile, w, cx| this.toggle_go_to_file(w, cx)))
            .on_action(cx.listener(|this, _: &FillSkeletonGaps, w, cx| this.fill_skeleton_gaps(w, cx)))
            .on_action(cx.listener(|this, _: &DuplicateCard, w, cx| this.on_active_card(CardCommand::Duplicate, w, cx)))
            .on_action(cx.listener(|this, _: &RenameCard, w, cx| this.on_active_card(CardCommand::Rename, w, cx)))
            .on_action(cx.listener(|this, _: &ArchiveCard, w, cx| this.on_active_card(CardCommand::Delete, w, cx)))
            .on_action(
                cx.listener(|this, _: &ExportCardImage, w, cx| this.on_active_card(CardCommand::ExportImage, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &GenerateCardArt, w, cx| this.on_active_card(CardCommand::GenerateArt(1), w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &AddArtVersion, w, cx| this.on_active_card(CardCommand::AddArtVersion, w, cx)),
            )
            .on_action(cx.listener(|this, _: &SuggestMissingFields, w, cx| {
                this.on_active_card(CardCommand::SuggestMissing, w, cx)
            }))
            .on_action(cx.listener(|this, _: &SuggestName, w, cx| this.on_active_card(fresh(Name), w, cx)))
            .on_action(cx.listener(|this, _: &SuggestTypeLine, w, cx| this.on_active_card(fresh(TypeLine), w, cx)))
            .on_action(cx.listener(|this, _: &SuggestRulesText, w, cx| this.on_active_card(fresh(RulesText), w, cx)))
            .on_action(cx.listener(|this, _: &SuggestFlavorText, w, cx| this.on_active_card(fresh(FlavorText), w, cx)))
            .on_action(cx.listener(|this, _: &SuggestRarity, w, cx| this.on_active_card(fresh(Rarity), w, cx)))
            .on_action(cx.listener(|this, _: &SuggestManaCost, w, cx| this.on_active_card(fresh(ManaCost), w, cx)))
            .on_action(
                cx.listener(|this, _: &SuggestPowerToughness, w, cx| this.on_active_card(fresh(PowerToughness), w, cx)),
            )
            .on_action(cx.listener(|this, _: &SuggestLoyalty, w, cx| this.on_active_card(fresh(Loyalty), w, cx)))
            .on_action(cx.listener(|this, _: &SuggestDefense, w, cx| this.on_active_card(fresh(Defense), w, cx)))
            .on_action(cx.listener(|this, _: &AgentFixLints, w, cx| this.on_active_card(ask(0), w, cx)))
            .on_action(cx.listener(|this, _: &AgentWriteFlavorText, w, cx| this.on_active_card(ask(1), w, cx)))
            .on_action(cx.listener(|this, _: &AgentSuggestArtPrompt, w, cx| this.on_active_card(ask(2), w, cx)))
            .on_action(cx.listener(|this, _: &AgentArtPromptAndArt, w, cx| this.on_active_card(ask(3), w, cx)))
            .on_action(
                cx.listener(|this, _: &AgentBalanceCheck, w, cx| this.on_active_card(CardCommand::BalanceCheck, w, cx)),
            )
            .on_action(cx.listener(|this, _: &AgentMakeVariant, w, cx| this.on_active_card(ask(4), w, cx)))
    }

    pub(super) fn render_palette(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let view = self.palette.as_ref()?.view.clone();
        Some(
            div()
                .id("palette-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(48.))
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.close_palette(window, cx)))
                .child(div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(view)),
        )
    }
}

/// Every file of the set as the go-to picker lists it, cards first (by
/// name, with their type, both as the app lists them in `set`,
/// [`crate::card_names`]; found by their other names too), then art,
/// then the rest; not the `hidden` cards.
fn go_to_items(root: &Path, hidden: &HashSet<PathBuf>, set: &card::SetMeta) -> (Vec<PathBuf>, Vec<PaletteItem>) {
    let art_dir = card::folders::art_dir(root);
    let names = crate::card_names::locale(set);
    let mut rows: Vec<(PathBuf, PaletteItem)> = project::entries(root, &|_| true)
        .into_iter()
        .filter(|entry| !entry.is_dir && !hidden.contains(&entry.path))
        .map(|entry| {
            let path = entry.path;
            let rel = card::paths::rel(root, &path);
            let name = render::file_name(&path);
            let folder = rel.strip_suffix(&name).unwrap_or_default().trim_end_matches('/').to_string();
            let card = files::is_card_file(&path)
                .then(|| Card::from_toml(&std::fs::read_to_string(&path).ok()?).ok())
                .flatten();
            let item = match card {
                Some(card) => {
                    let label = names.name(&card).to_string();
                    let mut aliases = card::lang::names_in(&card, &set.locale.code);
                    aliases.retain(|name| *name != label);
                    PaletteItem {
                        label,
                        detail: names.type_line(&card),
                        keys: "card".into(),
                        extra: format!("{rel} {}", card.rules_text.as_deref().unwrap_or("")),
                        boost: 20,
                        aliases,
                    }
                }
                None => {
                    let art = path.starts_with(&art_dir);
                    PaletteItem {
                        label: name,
                        detail: if art { String::new() } else { folder },
                        keys: if art { "art".into() } else { String::new() },
                        extra: String::new(),
                        boost: if art { 10 } else { 0 },
                        aliases: Vec::new(),
                    }
                }
            };
            (path, item)
        })
        .collect();
    rows.sort_by(|a, b| {
        b.1.boost.cmp(&a.1.boost).then_with(|| a.1.label.to_lowercase().cmp(&b.1.label.to_lowercase()))
    });
    rows.into_iter().unzip()
}
