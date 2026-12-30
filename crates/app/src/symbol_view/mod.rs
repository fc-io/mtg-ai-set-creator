//! Set symbol overview. A job produces one SVG, never five unrelated
//! images. The set's template paints it by rarity. New designs are saved
//! beside the active one; only Use on cards changes the selection.

mod model;
mod position;
mod render;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context as _, Result, ensure};
use card::set_symbol::{
    self,
    appearance::{self, Change},
    design,
    versions::{self, Source},
};
use gpui_kit::component::input::InputState;
use gpui_kit::*;

use crate::art::symbol_model::{Choice, Provider};
use crate::art::{ArtBackend, ArtRequest};
use card::attribution::AgentMark;

type Design = (String, Option<AgentMark>);

pub const TAB_FILE: &str = ".mtg/set-symbol";

pub enum Event {
    Generate(String),
    Created(String, Option<AgentMark>),
    Edit(Change),
    Open(String),
}

pub struct SymbolView {
    root: PathBuf,
    path: PathBuf,
    set: card::SetMeta,
    files: Vec<String>,
    active: Option<String>,
    selected: Option<String>,
    /// An unapplied design's size never leaks to the active design.
    preview_size: Option<i64>,
    preview_position: Option<appearance::Offset>,
    compare_original: bool,
    sample: card::Card,
    line: Option<position::Preview>,
    idea: Entity<InputState>,
    code: Entity<InputState>,
    message: Option<(String, bool)>,
    pending: Option<Task<()>>,
    generating_with: Option<String>,
    providers: Vec<Provider>,
    custom: Option<model::Custom>,
    detecting: Option<Task<()>>,
    _settings: Subscription,
    gems: Option<(blake3::Hash, Vec<Arc<RenderImage>>)>,
}

impl EventEmitter<Event> for SymbolView {}

impl SymbolView {
    pub fn new(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let set = card::project::load_set(&root).unwrap_or_default();
        let initial = card::magic_set::scryfall_code(&set).unwrap_or(&set.code).to_uppercase();
        let idea = cx.new(|cx| InputState::new(window, cx).placeholder("A crescent moon pierced by a sword"));
        let code = cx.new(|cx| {
            let mut field = InputState::new(window, cx).placeholder("Set code");
            field.set_value(initial, window, cx);
            field
        });
        let settings = cx.observe_global::<crate::settings::watch::SettingsChanged>(|view, cx| {
            view.refresh_models(cx);
            cx.notify();
        });
        let mut view = Self {
            sample: position::sample(&root),
            line: None,
            compare_original: false,
            preview_position: None,
            path: root.join(TAB_FILE),
            files: versions::list(&root),
            active: set_symbol::resolved(&root, &set),
            root,
            set,
            idea,
            code,
            selected: None,
            preview_size: None,
            pending: None,
            generating_with: None,
            providers: Vec::new(),
            custom: None,
            detecting: None,
            _settings: settings,
            message: None,
            gems: None,
        };
        view.refresh_models(cx);
        view
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        if let Some(line) = self.line.take() {
            cx.drop_image(line.image, None);
        }
        self.set = card::project::load_set(&self.root).unwrap_or_default();
        self.active = set_symbol::resolved(&self.root, &self.set);
        self.files = versions::list(&self.root);
        if self.selected.as_ref().is_some_and(|path| !self.files.contains(path)) {
            self.selected = None;
            self.preview_size = None;
            self.preview_position = None;
        }
        cx.notify();
    }

    fn size(&self) -> i64 {
        self.preview_size.unwrap_or_else(|| appearance::percent(&self.set))
    }

    fn resize(&mut self, size: i64, cx: &mut Context<Self>) {
        let size = size.clamp(appearance::MIN, appearance::MAX);
        if size == self.size() {
            return;
        }
        if self.selected.is_some() {
            self.preview_size = Some(size);
            self.message = None;
            cx.notify();
        } else {
            cx.emit(Event::Edit(Change::Resize(size)));
        }
    }

    pub fn applied(&mut self, edit: &Change, result: Result<()>, cx: &mut Context<Self>) {
        match result {
            Ok(()) => {
                self.selected = None;
                self.preview_size = None;
                self.preview_position = None;
                self.message = match edit {
                    Change::Reset => {
                        self.compare_original = false;
                        Some((
                            "Original symbol, size and position restored. Saved designs are unchanged.".into(),
                            false,
                        ))
                    }
                    Change::Use { .. } | Change::Place { .. } => {
                        Some(("In use on cards without their own symbol.".into(), false))
                    }
                    Change::Resize(_) | Change::Position(_) => None,
                };
                self.reload(cx);
            }
            Err(err) => self.fail(err, cx),
        }
    }

    fn fail(&mut self, err: anyhow::Error, cx: &mut Context<Self>) {
        self.message = Some((format!("{err:#}"), true));
        cx.notify();
    }

    fn finish(&mut self, source: Source, result: Result<Design>, cx: &mut Context<Self>) {
        self.pending = None;
        self.generating_with = None;
        let saved = result.and_then(|(svg, mark)| Ok((versions::save(&self.root, source, &svg)?, mark)));
        match saved {
            Ok((rel, mark)) => {
                self.selected = Some(rel.clone());
                self.preview_size = None;
                self.preview_position = None;
                self.message = Some(("Saved a new design. Choose Use on cards to apply it.".into(), false));
                self.reload(cx);
                cx.emit(Event::Created(rel, mark));
            }
            Err(err) => self.fail(err, cx),
        }
    }

    fn start(&mut self, source: Source, task: Task<Result<Design>>, cx: &mut Context<Self>) {
        self.message = None;
        self.pending = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |view, cx| view.finish(source, result, cx)).ok();
        }));
        cx.notify();
    }

    fn local(&mut self, cx: &mut Context<Self>) {
        let idea = self.idea.read(cx).value();
        let seed = format!("{} · {idea}", self.set.name);
        let svg = design::seal(&seed, self.files.len());
        self.finish(Source::Local, Ok((svg, None)), cx);
    }

    fn request(&mut self, cx: &mut Context<Self>) {
        if self.custom.is_some() {
            self.message = Some(("Choose Use model or Cancel before generating.".into(), true));
            cx.notify();
            return;
        }
        let idea = self.idea.read(cx).value().trim().to_owned();
        if idea.is_empty() {
            self.message = Some(("Describe the symbol to generate first.".into(), true));
            cx.notify();
            return;
        }
        cx.emit(Event::Generate(idea));
    }

    pub fn generate(&mut self, idea: String, backend: Arc<dyn ArtBackend>, cx: &mut Context<Self>) {
        if self.pending.is_some() {
            return;
        }
        let choice = match Choice::current() {
            Ok(choice) => choice,
            Err(error) => return self.fail(error, cx),
        };
        self.generating_with = Some(Self::model_label(cx));
        let requester = crate::attribution::requester(&self.root, cx);
        let task = cx.background_spawn(async move {
            let backend = match &choice {
                Some(choice) => choice.backend()?,
                None => backend,
            };
            ensure!(
                backend.name() != crate::art::placeholder::NAME,
                "Connect an image generator under Settings → AI, or make a geometric design."
            );
            let mut mark = crate::attribution::art_mark(backend.as_ref(), &requester);
            if let Some(choice) = choice {
                mark.model = choice.model;
            }
            let request = ArtRequest {
                prompts: vec![design::prompt(&idea)],
                aspect: 1.,
                n: 1,
                seed: idea,
                frame: card::Frame::Colorless,
                references: Vec::new(),
                images: Vec::new(),
            };
            let generated = backend.generate(request).await?;
            let first = generated
                .images
                .first()
                .with_context(|| generated.failures().unwrap_or_else(|| "No symbol was returned.".into()))?;
            Ok((trace_bytes(&first.bytes)?, Some(mark)))
        });
        self.start(Source::Generated, task, cx);
    }

    fn magic(&mut self, cx: &mut Context<Self>) {
        let code = self.code.read(cx).value().trim().to_owned();
        if code.is_empty() {
            self.message = Some(("Enter a Magic set code first.".into(), true));
            cx.notify();
            return;
        }
        let source = crate::magic_set::jobs::jobs(cx).read(cx).source();
        let task =
            cx.background_spawn(
                async move { crate::magic_set::symbol::for_code(&*source, &code).map(|svg| (svg, None)) },
            );
        self.start(Source::Magic, task, cx);
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import Symbol".into()),
        });
        cx.spawn(async move |this, cx| {
            let Some(file) = picker.await.ok().and_then(Result::ok).flatten().and_then(|v| v.into_iter().next()) else {
                return;
            };
            this.update(cx, |this, cx| {
                if this.pending.is_none() {
                    let task = cx.background_spawn(async move { import_file(&file).map(|svg| (svg, None)) });
                    this.start(Source::Import, task, cx);
                }
            })
            .ok();
        })
        .detach();
    }
}

fn trace_bytes(bytes: &[u8]) -> Result<String> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 << 20);
    reader.limits(limits);
    design::trace(&reader.decode()?)
}

fn import_file(path: &Path) -> Result<String> {
    let ext = path.extension().and_then(|ext| ext.to_str()).unwrap_or_default().to_ascii_lowercase();
    if ext == "mse-set" {
        let set = mse::Package::read(path)?;
        let (svg, _) =
            mse::symbol::package_svg(&set).context("This MSE set has no symbol")?.map_err(anyhow::Error::msg)?;
        return Ok(svg);
    }
    let bytes = card::platform::read_regular_head(path, (16 << 20) + 1)?;
    ensure!(bytes.len() <= 16 << 20, "Choose a symbol file smaller than 16 MB");
    match ext.as_str() {
        "mse-symbol" => {
            let text = std::str::from_utf8(&bytes)?;
            mse::symbol::svg::to_svg(&mse::symbol::parse(text)?, Some(text)).context("The MSE symbol is empty")
        }
        "svg" => card_render::svg_safe::clean_icon(&bytes),
        "png" | "jpg" | "jpeg" | "webp" => trace_bytes(&bytes),
        _ => anyhow::bail!("Choose an SVG, MSE symbol, MSE set, PNG, JPEG or WebP file."),
    }
}
