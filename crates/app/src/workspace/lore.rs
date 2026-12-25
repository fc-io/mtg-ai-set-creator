//! The set's lore in the workspace (`docs/lore.md`): New Lore Page… (a
//! page from a template, [`card::lore::Template`], picked in the palette),
//! New Creature Type… (a page in `lore/creature types/`, and an older
//! set's folder of another spelling moved there when it opens),
//! the agent's lore quick actions from the menus and the palette, and
//! writing the pages the agent's answers ask for ([`AgentAction::WriteLore`]).

use card::lore::Template;

use super::palette::PaletteKind;
use super::*;
use crate::agent::lore::{CARD_PROMPTS, DRAFT_PROMPT, PAGE_PROMPTS};
use crate::palette::{Palette, PaletteItem};

actions!(
    workspace,
    [
        NewLorePage,
        DraftLore,
        AgentLoreFlavorText,
        AgentLinkToLore,
        AgentExpandLorePage,
        AgentSuggestRelatedLore,
        AgentCheckLoreConsistency,
        ToggleLoreAlwaysForAgent,
        AddCreatureTypesToLore,
        NewCreatureType,
    ]
);

impl Workspace {
    /// New Lore Page…: asks which template.
    pub(super) fn new_lore_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = Template::ALL
            .iter()
            .map(|template| PaletteItem {
                label: template.label().to_string(),
                detail: match template.folder() {
                    "" => "lore/".to_string(),
                    folder => format!("lore/{folder}/"),
                },
                ..Default::default()
            })
            .collect();
        let view =
            cx.new(|cx| Palette::new("New lore page from a template…", "No template matches", items, window, cx));
        self.show_palette(view, PaletteKind::NewLore(Template::ALL.to_vec(), None), window, cx);
    }

    /// New Lore Page… in `folder` (a lore folder's "+" or right-click
    /// menu): the same template picker, the folder's own template first
    /// ([`Template::for_folder`]), then the page's name.
    pub(super) fn new_lore_page_in(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let first = Template::for_folder(&root, &folder);
        let templates: Vec<Template> =
            std::iter::once(first).chain(Template::ALL.into_iter().filter(|t| *t != first)).collect();
        let detail = format!("{}/", card::paths::rel(&root, &folder));
        let items = templates
            .iter()
            .map(|template| PaletteItem {
                label: template.label().to_string(),
                detail: detail.clone(),
                ..Default::default()
            })
            .collect();
        let view =
            cx.new(|cx| Palette::new("New lore page from a template…", "No template matches", items, window, cx));
        self.show_palette(view, PaletteKind::NewLore(templates, Some(folder)), window, cx);
    }

    /// New Lore Page… in a folder, the template picked: asks for the
    /// page's name.
    pub(super) fn name_lore_page(
        &mut self,
        template: Template,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = cx.new(|cx| {
            Palette::prompt(
                format!("New {} page: its name?", template.label().to_lowercase()),
                "",
                "Its title: the page is <folder>/<name>.md, headed # <Name>",
                window,
                cx,
            )
        });
        self.show_palette(view, PaletteKind::NewLoreName(template, folder), window, cx);
    }

    /// Writes a page from `template` named `name` in `folder`
    /// ([`Template::page_in`]) and opens it to edit, the tree on it.
    pub(super) fn create_lore_page_in(
        &mut self,
        template: Template,
        folder: PathBuf,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (path, text) = template.page_in(&folder, name);
        match files::atomic_write(&path, &text) {
            Ok(()) => self.open_new_lore_page(path, window, cx),
            Err(err) => self.notice = Some(format!("Couldn't make a lore page: {err}").into()),
        }
        cx.notify();
    }

    /// Duplicate on a lore page: a copy beside it titled "<Title> Copy"
    /// ([`card::lore::duplicate_page`]), opened.
    pub(super) fn duplicate_lore_page(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        // A copy lands in the set: never from behind a link nobody allowed.
        let result = card::links::check_take(&path).and_then(|()| card::platform::read_text(&path)).and_then(|text| {
            let (copy, text) = card::lore::duplicate_page(&path, &text);
            files::atomic_write(&copy, &text)?;
            Ok(copy)
        });
        match result {
            Ok(copy) => {
                self.refresh_entries_from(cx);
                self.open_path(copy, window, cx);
            }
            Err(err) => self.notice = Some(format!("Couldn't duplicate: {err}").into()),
        }
        cx.notify();
    }

    /// Shows a page just written: its folders open, the tab on its text.
    fn open_new_lore_page(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let mut folder = path.parent();
        while let Some(dir) = folder.filter(|dir| dir.starts_with(&root) && *dir != root) {
            self.expanded.insert(dir.to_path_buf());
            folder = dir.parent();
        }
        self.left_open = true;
        self.refresh_entries_from(cx);
        self.open_path(path, window, cx);
        if let Some(tab) = self.active_card_tab().cloned() {
            tab.update(cx, |tab, cx| tab.set_view(crate::card_tab::CardView::Toml, window, cx));
        }
    }

    /// Writes a page from `template` and opens it to edit, the tree on it.
    pub(super) fn create_lore_page(&mut self, template: Template, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let path = template.new_path(&root);
        match files::atomic_write(&path, &template.text(&template.title())) {
            Ok(()) => {
                let lore = card::folders::lore_dir(&root);
                self.expanded.insert(lore.clone());
                if let Some(folder) = path.parent().filter(|folder| *folder != lore) {
                    self.expanded.insert(folder.to_path_buf());
                }
                self.left_open = true;
                self.refresh_entries_from(cx);
                self.open_path(path.clone(), window, cx);
                if let Some(tab) = self.active_card_tab().cloned() {
                    tab.update(cx, |tab, cx| tab.set_view(crate::card_tab::CardView::Toml, window, cx));
                }
                let name = card::paths::rel(&root, &path);
                self.notice = Some(format!("Made {name}: rename it in the file tree (✎)").into());
            }
            Err(err) => self.notice = Some(format!("Couldn't make a lore page: {err}").into()),
        }
        cx.notify();
    }

    /// Sends a lore prompt to the agent. AI prompt: lore-actions
    pub(super) fn ask_lore(&mut self, prompt: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        self.right_open = true;
        self.agent.update(cx, |agent, cx| agent.ask(prompt, window, cx));
        cx.notify();
    }

    /// New Creature Type…: asks for the type's name.
    pub(super) fn new_creature_type(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|cx| {
            Palette::prompt(
                "New creature type: its name?".to_string(),
                "",
                "Such as “Troll”: a page in lore/creature types/ for what the type looks like and how it behaves, \
                 with the English subtype cards write on their type line",
                window,
                cx,
            )
        });
        self.show_palette(view, PaletteKind::NewCreatureType, window, cx);
    }

    /// Writes the page for the creature type `name`
    /// ([`card::lore::new_type_page`]) and opens it to edit, the tree on it.
    pub(super) fn create_creature_type(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if name.trim().is_empty() {
            return;
        }
        let root = self.root(cx);
        let dict = self.project.read(cx).set.locale.dict.clone();
        let (path, text) = card::lore::new_type_page(&root, name, &dict);
        match files::atomic_write(&path, &text) {
            Ok(()) => {
                let lore = card::folders::lore_dir(&root);
                self.expanded.insert(lore);
                self.expanded.insert(card::folders::creature_types_dir(&root));
                self.left_open = true;
                self.refresh_entries_from(cx);
                self.open_path(path, window, cx);
                if let Some(tab) = self.active_card_tab().cloned() {
                    tab.update(cx, |tab, cx| tab.set_view(crate::card_tab::CardView::Toml, window, cx));
                }
            }
            Err(err) => self.notice = Some(format!("Couldn't write the creature type's page: {err}").into()),
        }
        cx.notify();
    }

    /// A set from before `lore/creature types/`: its folder of another
    /// spelling moves there, cards' links following
    /// ([`card::lore::migrate_type_folder`]), in a history commit of its
    /// own. What to tell the user, if anything happened.
    pub(super) fn migrate_creature_types(&mut self, root: &std::path::Path, cx: &mut Context<Self>) -> Option<String> {
        if !card::lore::type_folder_needs_migration(root) {
            return None;
        }
        let history = self.history.clone();
        let guard = history.as_ref().and_then(|history| history.lock().ok());
        let snapshot = |message: &str| {
            if let Some(history) = &guard
                && history.changed_files().is_ok_and(|changed| !changed.is_empty())
                && let Err(err) = history.commit_by(message, card::history::Author::You)
            {
                eprintln!("mtg-ai-set-creator: history: {err:#}");
            }
        };
        snapshot("Snapshot on opening");
        let told = match card::lore::migrate_type_folder(root) {
            Ok(Some(old)) => Some(format!("Moved lore/{old}/ to lore/creature types/")),
            Ok(None) => None,
            Err(err) => Some(format!("Couldn't move the creature types to lore/creature types/: {err:#}")),
        };
        snapshot("Move the creature types to lore/creature types/");
        drop(guard);
        self.refresh_entries_from(cx);
        told
    }

    /// Lore: Add Creature Types to Pages…: asks the agent to add the
    /// `Creature type:` line to the pages that look like creature-type
    /// pages, carrying them whole ([`crate::agent::lore::creature_types_request`]).
    pub(super) fn add_creature_types_to_lore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        let root = self.root(cx);
        let cards: Vec<(PathBuf, card::Card)> = card::project::card_files(&root)
            .into_iter()
            .filter_map(|path| {
                let text = card::platform::read_text(&path).ok()?;
                Some((path, card::Card::from_toml(&text).ok()?))
            })
            .collect();
        let dict = self.project.read(cx).set.locale.dict.clone();
        let pages = card::lore::pages(&root);
        match crate::agent::lore::creature_types_request(&root, &pages, &cards, &dict) {
            Some((prompt, files)) => {
                self.right_open = true;
                self.agent.update(cx, |agent, cx| agent.ask_with_files(&prompt, files, window, cx));
            }
            None => self.notice = Some("No lore page to add a creature type to: every page about one has it".into()),
        }
        cx.notify();
    }

    /// Sends one of the lore page prompts, when a lore page is active.
    fn ask_about_page(&mut self, prompt: &str, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let on_page = self.active_card_tab().is_some_and(|tab| card::lore::is_page(&root, tab.read(cx).path()));
        if !on_page {
            self.notice = Some("Open a lore page first".into());
            cx.notify();
            return;
        }
        self.ask_lore(prompt, window, cx);
    }

    /// Lore: Always Read by the Agent: adds or removes the open lore page's
    /// `Agent: always` line.
    pub(super) fn toggle_lore_always(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        match self.active_card_tab().filter(|tab| card::lore::is_page(&root, tab.read(cx).path())) {
            Some(tab) => tab.update(cx, |tab, cx| tab.toggle_always_for_agent(window, cx)),
            None => self.notice = Some("Open a lore page first".into()),
        }
        cx.notify();
    }

    /// Writes a lore page the agent asked for, through its tab when it is
    /// open; the chip says whether it was made or changed.
    pub(super) fn write_agent_lore(
        &mut self,
        path: PathBuf,
        text: String,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Applied> {
        let tab = self.card_tab_for(&path, cx);
        let old = match &tab {
            Some(tab) => Some(tab.read(cx).text(cx)),
            None => match card::platform::read_text(&path) {
                Ok(text) => Some(text),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
                Err(err) => anyhow::bail!("{} can't be read ({err}), so it isn't replaced", path.display()),
            },
        };
        match tab {
            Some(tab) => tab.update(cx, |tab, cx| tab.set_text(&text, window, cx)),
            None => files::atomic_write(&path, &text)?,
        }
        let root = self.root(cx);
        let mut folder = path.parent();
        while let Some(dir) = folder.filter(|dir| dir.starts_with(&root) && *dir != root) {
            self.expanded.insert(dir.to_path_buf());
            folder = dir.parent();
        }
        // Its search index once the reply is carried out
        // ([`Self::apply_agent_actions`]).
        self.refresh_tree_rows(cx);
        if open {
            self.open_path(path.clone(), window, cx);
        }
        Ok(match old {
            Some(old) => {
                let mut chip = Applied::new("Updated", path);
                chip.changes = crate::agent::lore::line_changes(&old, &text);
                chip.before = Some(old);
                chip
            }
            None => {
                let mut chip = Applied::new("Created", path);
                chip.changes = vec![format!("{} lines", text.lines().count())];
                chip
            }
        })
    }

    /// Hooks the lore actions up to the workspace's element.
    pub(super) fn lore_actions(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_action(cx.listener(|this, _: &NewLorePage, w, cx| this.new_lore_page(w, cx)))
            .on_action(cx.listener(|this, _: &DraftLore, w, cx| this.ask_lore(DRAFT_PROMPT, w, cx)))
            .on_action(cx.listener(|this, _: &AgentLoreFlavorText, w, cx| {
                this.on_active_card(CardCommand::Ask(CARD_PROMPTS[0].1), w, cx)
            }))
            .on_action(cx.listener(|this, _: &AgentLinkToLore, w, cx| {
                this.on_active_card(CardCommand::Ask(CARD_PROMPTS[1].1), w, cx)
            }))
            .on_action(
                cx.listener(|this, _: &AgentExpandLorePage, w, cx| this.ask_about_page(PAGE_PROMPTS[0].1, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &AgentSuggestRelatedLore, w, cx| this.ask_about_page(PAGE_PROMPTS[1].1, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &AgentCheckLoreConsistency, w, cx| this.ask_about_page(PAGE_PROMPTS[2].1, w, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleLoreAlwaysForAgent, w, cx| this.toggle_lore_always(w, cx)))
            .on_action(cx.listener(|this, _: &AddCreatureTypesToLore, w, cx| this.add_creature_types_to_lore(w, cx)))
            .on_action(cx.listener(|this, _: &NewCreatureType, w, cx| this.new_creature_type(w, cx)))
    }
}
