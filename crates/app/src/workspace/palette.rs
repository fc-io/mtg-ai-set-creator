//! The pickers over the window ([`crate::palette`]): the command palette
//! (`⌘⇧P`), which runs any command of [`crate::commands::COMMANDS`] that
//! applies to the active tab, and Go to File… (`⌘P`, [`super::finder`]).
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
        SuggestCounter,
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
    /// New Lore Page… asking which template; in a folder (from its "+" or
    /// right-click menu), then asking for the page's name.
    NewLore(Vec<card::lore::Template>, Option<PathBuf>),
    /// New Lore Page… in a folder asking for the page's name.
    NewLoreName(card::lore::Template, PathBuf),
    /// A print run or booster tab's card picker (Replace with…, Add a card…).
    Cards(WeakEntity<CardTab>, crate::card_tab::CardPick, Vec<String>),
    /// Flag for Review… asking for a note on these card files (the first
    /// comment of each one's thread).
    FlagNote(Vec<PathBuf>),
    /// New Creature Type… asking for the type's name.
    NewCreatureType,
    /// Constructed's New Deck… in this collection's folder, and Duplicate… of
    /// this deck (its key), asking for the name.
    NewDeck(String),
    DuplicateDeck(String),
    /// A saved game of the set or library in this folder, by its permanent ID.
    RenameGame(PathBuf, String),
    /// Limited's Add Set…: these sets' folders, then a folder to choose.
    AddLimitedSet(Vec<PathBuf>),
}

pub(super) struct OpenPalette {
    pub view: Entity<Palette>,
    pub(super) kind: PaletteKind,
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
                    label: command.palette_label(&state),
                    detail: String::new(),
                    keys: commands::keys_for(&*(command.action)(), cx),
                    extra: context.to_string(),
                    boost: history.recency(command.name) as i32 * RECENT_WEIGHT,
                    aliases: Vec::new(),
                }
            })
            .collect();
        let hints = commands.iter().map(|&ix| COMMANDS[ix].ai_hint(&state)).collect();
        let view =
            cx.new(|cx| Palette::new("Run a command…", "No command matches", items, window, cx).with_hints(hints));
        self.show_palette(view, PaletteKind::Commands(commands), window, cx);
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
                (PaletteEvent::Text(name), PaletteKind::NewLoreName(template, folder)) => {
                    this.create_lore_page_in(*template, folder.clone(), name, window, cx)
                }
                (PaletteEvent::Text(name), PaletteKind::NewDeck(folder)) => {
                    let result = this.new_deck(folder, name, window, cx).map(drop);
                    this.say_error(result, cx);
                }
                (PaletteEvent::Text(name), PaletteKind::RenameGame(root, id)) => {
                    let result = this.rename_game(root, id, name, cx);
                    this.say_error(result, cx);
                }
                (PaletteEvent::Text(name), PaletteKind::DuplicateDeck(key)) => {
                    let result = this.duplicate_deck(key, name, window, cx).map(drop);
                    this.say_error(result, cx);
                }
                _ => {}
            }
            if let PaletteEvent::Confirm(ix) | PaletteEvent::ConfirmSplit(ix) = event {
                match open.kind {
                    PaletteKind::Commands(commands) => {
                        let command = &COMMANDS[commands[*ix]];
                        let mut history = History::load();
                        history.touch(command.name);
                        history.save();
                        if command.ai_hint(&this.menu_state(cx)).is_some() {
                            crate::ai_gate::open_setup(window, cx);
                        } else {
                            window.dispatch_action((command.action)(), cx);
                        }
                    }
                    PaletteKind::Files(paths) if matches!(event, PaletteEvent::ConfirmSplit(_)) => {
                        this.open_path_in_split(paths[*ix].clone(), window, cx)
                    }
                    PaletteKind::Files(paths) => this.open_path(paths[*ix].clone(), window, cx),
                    PaletteKind::NewRun(choices) => this.create_run(choices[*ix], window, cx),
                    PaletteKind::NewBoosters(kinds) => this.create_boosters(kinds[*ix], window, cx),
                    PaletteKind::NewLore(templates, None) => this.create_lore_page(templates[*ix], window, cx),
                    PaletteKind::NewLore(templates, Some(folder)) => {
                        this.name_lore_page(templates[*ix], folder, window, cx)
                    }
                    PaletteKind::Cards(tab, pick, names) => {
                        if let Some(tab) = tab.upgrade() {
                            tab.update(cx, |tab, cx| tab.pick_card(pick, &names[*ix], window, cx));
                        }
                    }
                    PaletteKind::AddLimitedSet(paths) => this.add_set_chosen(paths.get(*ix).cloned(), window, cx),
                    PaletteKind::FlagNote(_)
                    | PaletteKind::NewCreatureType
                    | PaletteKind::NewLoreName(..)
                    | PaletteKind::NewDeck(_)
                    | PaletteKind::RenameGame(..)
                    | PaletteKind::DuplicateDeck(_) => {}
                }
            }
            cx.notify();
        }));
        self.palette = Some(OpenPalette { view, kind });
        cx.notify();
    }

    pub(super) fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
    /// The pickers' own actions: a set's and Constructed's.
    pub(super) fn picker_actions(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_action(cx.listener(|this, _: &ToggleCommandPalette, w, cx| this.toggle_command_palette(w, cx)))
            .on_action(cx.listener(|this, _: &GoToFile, w, cx| this.toggle_go_to_file(w, cx)))
    }

    pub(super) fn palette_actions(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        fn ask(ix: usize) -> CardCommand {
            CardCommand::Ask(AGENT_PROMPTS[ix].1)
        }
        use card::fresh::FreshField::*;
        fn fresh(field: card::fresh::FreshField) -> CardCommand {
            CardCommand::SuggestFresh(field)
        }
        el.on_action(cx.listener(|this, _: &FillSkeletonGaps, w, cx| this.fill_skeleton_gaps(w, cx)))
            .on_action(cx.listener(|this, _: &DuplicateCard, w, cx| this.on_active_card(CardCommand::Duplicate, w, cx)))
            .on_action(cx.listener(|this, _: &RenameCard, w, cx| this.on_active_card(CardCommand::Rename, w, cx)))
            .on_action(cx.listener(|this, _: &ArchiveCard, w, cx| this.on_active_card(CardCommand::Delete, w, cx)))
            .on_action(
                cx.listener(|this, _: &ExportCardImage, w, cx| this.on_active_card(CardCommand::ExportImage, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &GenerateCardArt, w, cx| this.on_active_card(CardCommand::GenerateArt, w, cx)),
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
            .on_action(cx.listener(|this, _: &SuggestCounter, w, cx| this.on_active_card(fresh(Counter), w, cx)))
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
