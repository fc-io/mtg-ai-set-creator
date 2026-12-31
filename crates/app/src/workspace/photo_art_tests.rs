//! Generate with Reference Image, with real clicks and keys and a backend that
//! records what it is sent: the photo reaches the request only once the
//! box is ticked, is in memory only and is dropped when the request ends,
//! fails or is canceled, or when its dialog closes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

use futures::channel::oneshot;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::Workspace;
use super::no_ai_tests::{click, show_sidebar, shown};
use super::tests::{card, workspace};
use crate::art::photo::{Photo, tests as photos};
use crate::art::role::{Role, RoleImage};
use crate::art::{ArtBackend, ArtRequest, Generated, GeneratedImage};
use crate::card_tab::ArtBackendName;

const ROW: &str = "generate-with-reference";
/// The picked file's name: nowhere on disk, in a notice or in the history.
const FILE: &str = "anna-on-holiday.png";

/// What one request had: its photo (not kept alive) and its bytes, its
/// prompt, and how it is answered.
struct Sent {
    photo: Weak<Photo>,
    jpeg: Vec<u8>,
    /// What the model is told of it.
    note: String,
    request: ArtRequest,
    answer: Option<oneshot::Sender<anyhow::Result<Generated>>>,
}

/// Art that waits for the test's answer, holding the request until then
/// as the real backends do.
struct Recorder {
    name: &'static str,
    takes: bool,
    sent: Arc<Mutex<Vec<Sent>>>,
}

impl ArtBackend for Recorder {
    fn name(&self) -> &str {
        self.name
    }

    fn takes_references(&self) -> bool {
        self.takes
    }

    fn generate(&self, request: ArtRequest) -> futures::future::BoxFuture<'static, anyhow::Result<Generated>> {
        let (answer, answered) = oneshot::channel();
        let photo = request.images.first().map(|image| image.image.clone());
        self.sent.lock().unwrap().push(Sent {
            photo: photo.as_ref().map(Arc::downgrade).unwrap_or_default(),
            jpeg: photo.map(|photo| photo.jpeg().to_vec()).unwrap_or_default(),
            note: request.images.first().map(|image| image.note(1)).unwrap_or_default(),
            request: ArtRequest { images: Vec::new(), ..request.clone() },
            answer: Some(answer),
        });
        Box::pin(async move {
            let result = answered.await?;
            drop(request);
            result
        })
    }
}

struct Stage<'a> {
    workspace: Entity<Workspace>,
    cx: &'a mut VisualTestContext,
    set: tempfile::TempDir,
    /// Where the photo is picked from, outside the set.
    elsewhere: tempfile::TempDir,
    sent: Arc<Mutex<Vec<Sent>>>,
}

/// The card alpha open, with `name` drawing.
fn stage<'a>(name: &'static str, takes: bool, cx: &'a mut TestAppContext) -> Stage<'a> {
    let (workspace, cx, set) = workspace(&["alpha"], cx);
    let mut stage = Stage { workspace, cx, set, elsewhere: tempfile::tempdir().unwrap(), sent: Default::default() };
    stage.draw_with(name, takes);
    let path = card(&stage.workspace, "alpha", stage.cx);
    stage.workspace.update_in(stage.cx, |this, window, cx| {
        this.right_open = false;
        this.open_path(path, window, cx)
    });
    stage.cx.run_until_parked();
    show_sidebar(&stage.workspace, stage.cx);
    stage
}

impl Stage<'_> {
    fn draw_with(&mut self, name: &'static str, takes: bool) {
        let backend = Recorder { name, takes, sent: self.sent.clone() };
        self.workspace.update(self.cx, |this, cx| {
            this.art_backend = Arc::new(backend);
            cx.set_global(ArtBackendName(name.into()));
        });
    }

    fn click(&mut self, id: &'static str) {
        self.cx.update(|window, cx| window.render_frame(cx));
        self.cx.update(|window, cx| window.click(id, cx));
        self.cx.run_until_parked();
        self.cx.update(|window, cx| window.render_frame(cx));
    }

    /// Clicks the row and picks a photo made from `seed`.
    fn pick(&mut self, seed: u8) -> Vec<u8> {
        assert!(shown(ROW, self.cx));
        click(ROW, self.cx);
        assert!(self.cx.did_prompt_for_paths(), "a file picker opens");
        let file = self.elsewhere.path().join(FILE);
        let bytes = photos::png(seed, 60, 80);
        std::fs::write(&file, &bytes).unwrap();
        self.cx.simulate_path_prompt_response(|options| {
            assert!(options.files && !options.directories && !options.multiple);
            Some(vec![file])
        });
        self.cx.run_until_parked();
        self.cx.update(|window, cx| window.render_frame(cx));
        bytes
    }

    fn asking(&mut self) -> bool {
        self.workspace.read_with(self.cx, |this, _| this.photo_art.is_some())
    }

    /// Picks `role` in the menu, with the mouse.
    fn choose(&mut self, role: Role) {
        self.click("reference-role");
        self.cx.run_until_parked();
        self.cx.update(|window, cx| window.render_frame(cx));
        let selector: &'static str = Box::leak(crate::photo_dialog::role_selector(role).into_boxed_str());
        let at = self.cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} isn't in the menu")).center();
        self.cx.simulate_click(at, gpui_kit::Modifiers::default());
        self.cx.run_until_parked();
        self.cx.update(|window, cx| window.render_frame(cx));
        assert_eq!(self.role(), role);
    }

    fn role(&mut self) -> Role {
        self.workspace.read_with(self.cx, |this, cx| this.photo_art.as_ref().unwrap().dialog.read(cx).role())
    }

    fn there(&mut self, id: &'static str) -> bool {
        self.cx.update(|window, _| window.try_find(id).is_some())
    }

    /// The photo the dialog holds.
    fn held(&mut self) -> Weak<Photo> {
        self.workspace.read_with(self.cx, |this, cx| this.photo_art.as_ref().unwrap().dialog.read(cx).held())
    }

    fn sent(&self) -> usize {
        self.sent.lock().unwrap().len()
    }

    /// Request `ix`'s photo, if anything still holds it.
    fn alive(&self, ix: usize) -> bool {
        self.sent.lock().unwrap()[ix].photo.upgrade().is_some()
    }

    fn answer(&mut self, ix: usize, result: anyhow::Result<Generated>) {
        let answer = self.sent.lock().unwrap()[ix].answer.take().unwrap();
        answer.send(result).ok();
        self.cx.run_until_parked();
    }

    fn notice(&mut self) -> String {
        self.workspace.read_with(self.cx, |this, _| this.notice.clone().unwrap_or_default().to_string())
    }
}

/// Every file under `dir`, with its bytes.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            all.extend(files(&path));
        } else {
            all.insert(path.clone(), std::fs::read(&path).unwrap_or_default());
        }
    }
    all
}

fn holds(bytes: &[u8], part: &[u8]) -> bool {
    bytes.windows(part.len()).any(|window| window == part)
}

#[gpui_kit::test]
fn the_photo_reaches_the_request_and_nothing_else(cx: &mut TestAppContext) {
    let mut stage = stage("Codex (ChatGPT)", true, cx);
    let before = files(stage.set.path());
    let picked = stage.pick(11);
    assert!(stage.asking());
    // Not sent, nor written, while it asks.
    assert_eq!(stage.sent(), 0);
    let held = stage.held();
    stage.click("photo-consent");
    stage.click("photo-generate");
    assert!(!stage.asking());
    assert_eq!(stage.sent(), 1);
    let (jpeg, request) = {
        let sent = stage.sent.lock().unwrap();
        (sent[0].jpeg.clone(), sent[0].request.clone())
    };
    assert_eq!(jpeg, Photo::decode(&picked).unwrap().jpeg(), "the picked photo");
    assert_eq!(request.n, 1);
    assert!(request.prompt(0).starts_with("alpha, a Creature"), "the card's own prompt: {}", request.prompt(0));
    assert!(request.prompt(0).contains(crate::art::prompt::STYLE_OVERRIDES), "and its art style");
    assert!(stage.alive(0), "the request holds it while it draws");

    // The image arrives as any other; the photo goes.
    let image = photos::png(12, 90, 60);
    stage.answer(0, Ok(vec![GeneratedImage { bytes: image.clone() }].into()));
    assert!(!stage.alive(0) && held.upgrade().is_none(), "dropped with the request");
    let after = files(stage.set.path());
    let new: Vec<&PathBuf> = after.keys().filter(|path| !before.contains_key(*path)).collect();
    let art = stage.set.path().join("card art/alpha.png");
    assert_eq!(after.get(&art), Some(&image), "{new:?}");
    for (path, bytes) in &after {
        assert!(!holds(bytes, &jpeg) && !holds(bytes, &picked), "{} has the photo", path.display());
        assert!(!holds(bytes, b"anna-on-holiday"), "{} names it", path.display());
    }
    assert!(new.iter().all(|path| **path == art || path.starts_with(stage.set.path().join(".mtg"))), "{new:?}");
    // The history's objects are packed: what it tracks and says instead.
    let history = stage.set.path().join(".mtg/history.git");
    if history.exists() {
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git").arg("--git-dir").arg(&history).args(args).output().unwrap();
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        let (log, tree) = (git(&["log", "--format=%B"]), git(&["ls-tree", "-r", "--name-only", "HEAD"]));
        for said in [&log, &tree] {
            assert!(!said.contains("anna") && !said.to_lowercase().contains("photo"), "{said}");
        }
    }
    assert!(!photos::in_temp(&jpeg));
    assert!(crate::settings::settings_file().is_none_or(|file| !file.exists()), "no settings in the tests");
    assert!(!stage.notice().contains("anna"), "{}", stage.notice());
}

#[gpui_kit::test]
fn nothing_is_sent_until_the_box_is_ticked_each_time(cx: &mut TestAppContext) {
    let mut stage = stage("OpenAI test", true, cx);
    stage.pick(21);
    stage.click("photo-generate");
    stage.cx.simulate_keystrokes("enter");
    assert!(stage.asking(), "it still asks");
    assert_eq!(stage.sent(), 0);
    // Ticked and unticked again: no.
    stage.click("photo-consent");
    stage.click("photo-consent");
    stage.click("photo-generate");
    assert_eq!(stage.sent(), 0);
    stage.click("photo-consent");
    stage.click("photo-generate");
    assert_eq!(stage.sent(), 1);
    stage.answer(0, Err(anyhow::anyhow!("refused")));
    // The next photo asks again.
    stage.pick(22);
    stage.click("photo-generate");
    assert!(stage.asking());
    assert_eq!(stage.sent(), 1);
}

#[gpui_kit::test]
fn disconnecting_image_generation_blocks_both_generate_and_enter(cx: &mut TestAppContext) {
    let mut stage = stage("OpenAI test", true, cx);
    stage.pick(31);
    stage.click("photo-consent");
    stage.draw_with(crate::art::placeholder::NAME, false);
    stage.click("photo-generate");
    stage.cx.simulate_keystrokes("enter");
    stage.cx.run_until_parked();
    assert!(stage.asking());
    assert_eq!(stage.sent(), 0);
}

#[gpui_kit::test]
fn a_backend_changed_while_it_asks_is_asked_about_again(cx: &mut TestAppContext) {
    let mut stage = stage("OpenAI test", true, cx);
    stage.pick(31);
    stage.click("photo-consent");
    stage.draw_with("Codex (ChatGPT)", true);
    stage.click("photo-generate");
    assert!(stage.asking());
    assert_eq!(stage.sent(), 0, "not sent to someone the person wasn't told of");
    stage.click("photo-consent");
    stage.click("photo-generate");
    assert_eq!(stage.sent(), 1);
}

#[gpui_kit::test]
fn the_photo_goes_when_the_dialog_closes_or_the_request_fails_or_is_canceled(cx: &mut TestAppContext) {
    let mut stage = stage("OpenAI test", true, cx);
    for close in ["photo-cancel", "photo-close", "escape"] {
        stage.pick(41);
        let held = stage.held();
        assert!(held.upgrade().is_some());
        match close {
            "escape" => {
                stage.cx.simulate_keystrokes("escape");
                stage.cx.run_until_parked();
            }
            button => stage.click(button),
        }
        assert!(!stage.asking(), "{close}");
        assert!(held.upgrade().is_none(), "{close} drops the photo");
    }
    assert_eq!(stage.sent(), 0);
    // A failed request: its message stays, the photo doesn't.
    stage.pick(42);
    stage.click("photo-consent");
    stage.click("photo-generate");
    stage.answer(0, Err(anyhow::anyhow!("refused")));
    assert!(!stage.alive(0));
    let job = stage.workspace.read_with(stage.cx, |this, _| {
        assert_eq!(this.art_jobs[0].error.as_deref(), Some("refused"));
        this.art_jobs[0].id
    });
    stage.workspace.update_in(stage.cx, |this, window, cx| this.drop_art_job(job, window, cx));
    // A canceled one.
    stage.pick(43);
    stage.click("photo-consent");
    stage.click("photo-generate");
    assert!(stage.alive(1));
    stage.workspace.update_in(stage.cx, |this, window, cx| {
        let job = this.art_jobs[0].id;
        this.drop_art_job(job, window, cx)
    });
    stage.cx.run_until_parked();
    assert!(!stage.alive(1));
}

#[gpui_kit::test]
fn a_backend_that_takes_no_images_has_it_disabled(cx: &mut TestAppContext) {
    let mut stage = stage("mflux schnell (local)", false, cx);
    assert!(shown(ROW, stage.cx), "still there, to be found");
    click(ROW, stage.cx);
    assert!(!stage.cx.did_prompt_for_paths(), "a click does nothing");
    assert!(!stage.asking());
    let why = crate::photo_dialog::refusal("mflux schnell (local)");
    assert!(
        why.contains("mflux schnell (local) can't use a reference image") && why.contains("Codex or OpenAI"),
        "{why}"
    );
    // Generate art still works.
    click("generate-art-1", stage.cx);
    assert_eq!(stage.sent(), 1);
    // And no other way in sends one.
    let path = card(&stage.workspace, "alpha", stage.cx);
    let photo = RoleImage::new(Arc::new(Photo::decode(&photos::png(51, 8, 8)).unwrap()), Role::Setting, "");
    let options = super::art_jobs::ArtOptions { image: Some(photo), ..Default::default() };
    let err = stage
        .workspace
        .update_in(stage.cx, |this, window, cx| this.generate_face_art_with(&path, 0, 1, options, window, cx))
        .unwrap_err();
    assert_eq!(err.to_string(), why);
    assert_eq!(stage.sent(), 1);
}

#[gpui_kit::test]
fn a_file_that_isnt_a_photo_says_so_without_naming_it(cx: &mut TestAppContext) {
    let mut stage = stage("OpenAI test", true, cx);
    click(ROW, stage.cx);
    let file = stage.elsewhere.path().join(FILE);
    std::fs::write(&file, "not a photo").unwrap();
    stage.cx.simulate_path_prompt_response(|_| Some(vec![file]));
    stage.cx.run_until_parked();
    assert!(!stage.asking());
    assert_eq!(stage.notice(), "Pick a JPEG, PNG, WebP or HEIC image");
}

#[gpui_kit::test]
fn each_role_is_sent_with_its_words_and_only_a_person_needs_the_tick(cx: &mut TestAppContext) {
    let mut stage = stage("Codex (ChatGPT)", true, cx);
    for (ix, role) in Role::ALL.into_iter().enumerate() {
        stage.pick(70 + ix as u8);
        assert_eq!(stage.role(), Role::Character, "every time from the start");
        assert!(stage.there("photo-consent"));
        if role != Role::Character {
            stage.choose(role);
        }
        assert_eq!(stage.there("photo-consent"), role.needs_consent(), "{role:?}");
        if role.needs_consent() {
            stage.click("photo-generate");
            assert_eq!(stage.sent(), ix, "not without the tick");
            stage.click("photo-consent");
        }
        stage.click("photo-generate");
        assert!(!stage.asking(), "{role:?}");
        assert_eq!(stage.sent(), ix + 1);
        assert_eq!(stage.sent.lock().unwrap()[ix].note, role.note(1), "{role:?}");
        stage.answer(ix, Err(anyhow::anyhow!("refused")));
        assert!(!stage.alive(ix));
        // Its tile and message go, so the row stays where it is.
        stage.workspace.update_in(stage.cx, |this, window, cx| {
            let job = this.art_jobs[0].id;
            this.drop_art_job(job, window, cx)
        });
    }
}

#[gpui_kit::test]
fn a_person_and_other_images_have_their_own_words(cx: &mut TestAppContext) {
    let mut stage = stage("OpenAI gpt-image-2.6-sunburst", true, cx);
    stage.pick(85);
    let person = [
        "Use a photo of a real person",
        "The person in this photo becomes the main character in the art for alpha.",
        "The photo is sent to OpenAI (gpt-image-2.6-sunburst, with your API key) to create the image, and is handled \
         under their terms. This app doesn't save the photo; next time you choose it again.",
        "Never use this for nude, sexual or humiliating images of anyone. The app asks the AI not to make them.",
    ];
    let other = [
        "Generate with Reference Image",
        "The image is sent to OpenAI (gpt-image-2.6-sunburst, with your API key) to create the art, and is handled \
         under their terms. This app doesn't save the image; next time you choose it again.",
    ];
    let said = |stage: &mut Stage| {
        stage.workspace.read_with(stage.cx, |this, cx| {
            let dialog = this.photo_art.as_ref().unwrap().dialog.read(cx);
            let mut said = vec![dialog.title().to_string()];
            said.extend(dialog.notice());
            said
        })
    };
    assert_eq!(said(&mut stage), person);
    assert!(person.iter().all(|text| stage.there(text)) && !other.iter().any(|text| stage.there(text)));
    assert_eq!(
        crate::photo_dialog::CONSENT,
        "This is me, or the person has given me permission to use their photo like this, including sending it to \
         OpenAI."
    );
    assert!(stage.there("photo-consent"));
    for role in Role::ALL.into_iter().skip(1) {
        stage.choose(role);
        assert_eq!(said(&mut stage), other, "{role:?}");
        assert!(other.iter().all(|text| stage.there(text)) && !person.iter().any(|text| stage.there(text)));
        assert!(!stage.there("photo-consent"), "{role:?}");
    }
    for text in person.iter().chain(&other).chain([&crate::photo_dialog::CONSENT]) {
        let text = text.to_lowercase();
        assert!(!["adult", "years", " age", "18", "minor"].iter().any(|word| text.contains(word)), "{text}");
    }
    // With the ChatGPT sign-in, it says so.
    stage.click("photo-cancel");
    stage.draw_with("Codex (ChatGPT)", true);
    stage.pick(86);
    assert!(said(&mut stage)[2].contains(", via your ChatGPT account) to create the image"));
}

/// Why the provider refused is on the card, in its own words.
#[gpui_kit::test]
fn a_refusals_reason_is_shown(cx: &mut TestAppContext) {
    let mut stage = stage("OpenAI test", true, cx);
    stage.pick(87);
    stage.click("photo-consent");
    stage.click("photo-generate");
    let why = "OpenAI refused to make this image: Your request was rejected by the safety system. Reason: sexual.";
    stage.answer(0, Err(anyhow::anyhow!(why)));
    stage.cx.update(|window, cx| window.render_frame(cx));
    assert!(stage.there(why), "in the sidebar");
}

#[gpui_kit::test]
fn a_tick_is_only_for_the_role_it_was_given_for(cx: &mut TestAppContext) {
    let mut stage = stage("Codex (ChatGPT)", true, cx);
    stage.pick(81);
    stage.click("photo-consent");
    stage.choose(Role::Setting);
    stage.choose(Role::Character);
    stage.click("photo-generate");
    stage.cx.simulate_keystrokes("enter");
    assert!(stage.asking());
    assert_eq!(stage.sent(), 0);
    // Another provider is told of before anything goes, without a tick too.
    stage.choose(Role::Sketch);
    stage.draw_with("OpenAI test", true);
    stage.click("photo-generate");
    assert!(stage.asking());
    assert_eq!(stage.sent(), 0);
    stage.click("photo-generate");
    assert_eq!(stage.sent(), 1);
}

/// The keys of an open menu are the menu's: they neither send nor close.
#[gpui_kit::test]
fn the_menus_keys_dont_send_or_close_the_dialog(cx: &mut TestAppContext) {
    let mut stage = stage("Codex (ChatGPT)", true, cx);
    stage.pick(82);
    // A role that could be sent.
    stage.choose(Role::Subject);
    stage.click("reference-role");
    stage.cx.simulate_keystrokes("down enter");
    stage.cx.run_until_parked();
    assert!(stage.asking());
    assert_eq!(stage.sent(), 0, "Enter picked from the menu");
    stage.cx.update(|window, cx| window.render_frame(cx));
    stage.click("reference-role");
    stage.cx.simulate_keystrokes("escape");
    stage.cx.run_until_parked();
    assert!(stage.asking(), "Escape closed the menu only");
    stage.cx.simulate_keystrokes("escape");
    stage.cx.run_until_parked();
    assert!(!stage.asking());
}

/// What to take from the image goes to the model and nowhere else.
#[gpui_kit::test]
fn what_to_take_from_it_is_sent_and_kept_nowhere(cx: &mut TestAppContext) {
    let mut stage = stage("Codex (ChatGPT)", true, cx);
    stage.pick(83);
    stage.choose(Role::Subject);
    let input =
        stage.workspace.read_with(stage.cx, |this, cx| this.photo_art.as_ref().unwrap().dialog.read(cx).take_input());
    stage.cx.update(|window, cx| input.update(cx, |input, cx| input.focus(window, cx)));
    stage.cx.simulate_input("only the zebrasword");
    stage.cx.simulate_keystrokes("enter");
    stage.cx.run_until_parked();
    assert_eq!(stage.sent(), 1, "Enter in the field generates");
    let note = stage.sent.lock().unwrap()[0].note.clone();
    assert_eq!(note, format!("{} About image 1, the user says: \"only the zebrasword\".", Role::Subject.note(1)));
    stage.answer(0, Ok(vec![GeneratedImage { bytes: photos::png(84, 90, 60) }].into()));
    for (path, bytes) in files(stage.set.path()) {
        assert!(!holds(&bytes, b"zebrasword"), "{} has it", path.display());
    }
    let history = stage.set.path().join(".mtg/history.git");
    let log = std::process::Command::new("git").arg("--git-dir").arg(&history).args(["log", "-p"]).output().unwrap();
    assert!(!holds(&log.stdout, b"zebrasword"));
    assert!(!stage.notice().contains("zebrasword"));
}

/// The example in the empty "What to take from it" field fits the role
/// picked: a person's isn't about a sword.
#[gpui_kit::test]
fn what_to_take_has_an_example_for_each_role(cx: &mut TestAppContext) {
    let mut stage = stage("Codex (ChatGPT)", true, cx);
    stage.pick(85);
    let shown = |stage: &mut Stage| {
        stage
            .workspace
            .read_with(stage.cx, |this, cx| this.photo_art.as_ref().unwrap().dialog.read(cx).example().to_string())
    };
    assert_eq!(shown(&mut stage), Role::Character.example());
    assert!(!shown(&mut stage).contains("sword"));
    let mut examples = vec![shown(&mut stage)];
    for role in [Role::Subject, Role::Composition, Role::Setting, Role::Colors, Role::Sketch, Role::Character] {
        stage.choose(role);
        assert_eq!(shown(&mut stage), role.example(), "{role:?}");
        examples.push(shown(&mut stage));
    }
    examples.sort();
    examples.dedup();
    assert_eq!(examples.len(), Role::ALL.len(), "each role has its own");
}
