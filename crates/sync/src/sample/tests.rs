use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::path::Path;

use serde_json::json;

use super::fetch::{Cache, FetchError, Source, fetch, install, latest};
use super::pack::{files, pack, unpack, verify};
use super::release::{newest, sample_releases, tag_version};
use super::*;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn sample(root: &Path) {
    write(root, "set.toml", "name = \"Sample Set\"\ncode = \"SMP\"\n");
    write(root, "card/bear.toml", "name = \"Bear\"\n");
    write(root, "card art/bear.png", "not really a png");
    write(root, "print runs/main.toml", "name = \"Main\"\n");
    write(root, ".mtg/history.git/HEAD", "ref");
    write(root, "export/cards.xml", "<x/>");
    write(root, ".DS_Store", "junk");
    write(root, "card/.DS_Store", "junk");
    write(root, "card/x.toml.partial", "half");
}

#[test]
fn zips_and_unzips_the_set_without_the_apps_files() {
    let dir = tempfile::tempdir().unwrap();
    let set = dir.path().join("set");
    sample(&set);
    assert_eq!(files(&set).unwrap(), ["card art/bear.png", "card/bear.toml", "print runs/main.toml", "set.toml"]);
    let (zip, manifest) = pack(&set, &dir.path().join("out"), 3).unwrap();
    assert_eq!(zip.file_name().unwrap(), "mtg-sample-set-3.zip");
    assert_eq!((manifest.set_code.as_str(), manifest.set_name.as_str()), ("SMP", "Sample Set"));
    assert_eq!((manifest.version, manifest.files), (3, 4));
    assert_eq!(manifest.size, std::fs::metadata(&zip).unwrap().len());
    assert_eq!(Manifest::read(&dir.path().join("out/mtg-sample-set-3.json")).unwrap(), manifest);
    verify(&zip, &manifest).unwrap();

    let dest = dir.path().join("unpacked");
    assert_eq!(unpack(&zip, &dest).unwrap(), 4);
    assert_eq!(files(&dest).unwrap(), files(&set).unwrap());
    assert_eq!(std::fs::read_to_string(dest.join("card/bear.toml")).unwrap(), "name = \"Bear\"\n");
    assert!(!dest.join(".mtg").exists() && !dest.join("export").exists() && !dest.join(".DS_Store").exists());
    assert!(unpack(&zip, &dest).is_err(), "never over a folder that is there");
}

#[test]
fn the_same_files_make_the_same_zip() {
    let dir = tempfile::tempdir().unwrap();
    let set = dir.path().join("set");
    sample(&set);
    let (_, one) = pack(&set, &dir.path().join("a"), 1).unwrap();
    let (_, again) = pack(&set, &dir.path().join("b"), 1).unwrap();
    assert_eq!(one.sha256, again.sha256);
    let (_, two) = pack(&set, &dir.path().join("c"), 2).unwrap();
    assert_eq!(one.content_sha256, two.content_sha256, "the content hash ignores the version");
    write(&set, "card/bear.toml", "name = \"Big Bear\"\n");
    let (_, changed) = pack(&set, &dir.path().join("d"), 2).unwrap();
    assert_ne!(changed.content_sha256, two.content_sha256);
}

#[test]
fn a_damaged_zip_fails_its_checksum() {
    let dir = tempfile::tempdir().unwrap();
    let set = dir.path().join("set");
    sample(&set);
    let (zip, manifest) = pack(&set, dir.path(), 1).unwrap();
    let mut bytes = std::fs::read(&zip).unwrap();
    let last = bytes.len() - 30;
    bytes[last] ^= 0xff;
    std::fs::write(&zip, bytes).unwrap();
    assert!(verify(&zip, &manifest).unwrap_err().to_string().contains("damaged"));
}

fn release(tag: &str, draft: bool) -> serde_json::Value {
    let n = tag_version(tag).unwrap_or(0);
    json!({"tag_name": tag, "draft": draft, "assets": [
        {"id": n * 10 + 1, "name": zip_name(n), "size": 100},
        {"id": n * 10 + 2, "name": manifest_name(n), "size": 10},
    ]})
}

#[test]
fn picks_the_newest_sample_release() {
    assert_eq!(tag_version("sample-set-v12"), Some(12));
    assert_eq!(tag_version("v0.2.0"), None);
    let releases = json!([
        release("v0.3.0", false),
        release("sample-set-v2", false),
        release("sample-set-v10", false),
        release("sample-set-v11", true),
        {"tag_name": "sample-set-v12", "draft": false, "assets": [{"id": 1, "name": "other.zip", "size": 1}]},
        release("sample-set-v9", false),
    ]);
    let found = newest(&releases).unwrap();
    assert_eq!((found.version, found.tag.as_str()), (10, "sample-set-v10"), "by number, no drafts, assets needed");
    assert_eq!((found.zip.id, found.manifest.id), (101, 102));
    let versions: Vec<u32> = sample_releases(&releases).iter().map(|release| release.version).collect();
    assert_eq!(versions, [10, 9, 2]);
    assert!(newest(&json!([release("v1.0.0", false)])).is_none());
}

#[test]
fn names_folders_around_ones_already_there() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(free_folder(dir.path(), "Sample Set"), dir.path().join("Sample Set"));
    std::fs::create_dir(dir.path().join("Sample Set")).unwrap();
    std::fs::create_dir(dir.path().join("Sample Set 2")).unwrap();
    assert_eq!(free_folder(dir.path(), "Sample Set"), dir.path().join("Sample Set 3"));
    assert_eq!(local_copy(dir.path()), None, "folders of that name that aren't the app's copy");
    let manifest = Manifest {
        set_code: "SMP".into(),
        set_name: "Sample Set".into(),
        version: 1,
        files: 1,
        size: 1,
        sha256: "x".into(),
        content_sha256: "y".into(),
    };
    mark(&dir.path().join("Sample Set 2"), &manifest).unwrap();
    assert_eq!(local_copy(dir.path()), Some(dir.path().join("Sample Set 2")));
    assert_eq!(marked(&dir.path().join("Sample Set 2")).unwrap().version, 1);
}

#[test]
fn keeps_the_old_copy_beside_the_fresh_one_on_reset() {
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("Sample Set");
    let kept = |name: &str| dir.path().join(name);
    assert_eq!(before_reset_folder(&copy, "2026-11-22"), kept("Sample Set (before reset 2026-11-22)"));
    std::fs::create_dir(kept("Sample Set (before reset 2026-11-22)")).unwrap();
    assert_eq!(before_reset_folder(&copy, "2026-11-22"), kept("Sample Set (before reset 2026-11-22) 2"));
    std::fs::create_dir(kept("Sample Set (before reset 2026-11-22) 2")).unwrap();
    assert_eq!(before_reset_folder(&copy, "2026-11-22"), kept("Sample Set (before reset 2026-11-22) 3"));
    assert_eq!(before_reset_folder(&copy, "2026-11-23"), kept("Sample Set (before reset 2026-11-23)"));
    // "Sample Set 2" (when "Sample Set" was taken) keeps its old copy as the same name.
    let second = dir.path().join("Sample Set 2");
    assert_eq!(before_reset_folder(&second, "2026-11-23"), kept("Sample Set (before reset 2026-11-23)"));
}

#[test]
fn the_kept_copy_is_no_longer_the_apps_copy() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = Manifest {
        set_code: "SMP".into(),
        set_name: "Sample Set".into(),
        version: 1,
        files: 1,
        size: 1,
        sha256: "x".into(),
        content_sha256: "y".into(),
    };
    let kept = dir.path().join("Sample Set (before reset 2026-11-22)");
    mark(&kept, &manifest).unwrap();
    assert_eq!(local_copy(dir.path()), Some(kept.clone()));
    unmark(&kept).unwrap();
    assert_eq!(local_copy(dir.path()), None);
    unmark(&kept).unwrap();
}

/// A stand-in for api.github.com: answers `GET <path>` from `routes`,
/// with 404 for anything else, and when `token` is set only to requests
/// that carry it (as GitHub hides a private repository).
fn stub(routes: HashMap<String, Vec<u8>>, token: Option<&'static str>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).ok();
            let path = line.split_whitespace().nth(1).unwrap_or_default().to_string();
            let mut authorised = token.is_none();
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap_or(0) == 0 || header.trim().is_empty() {
                    break;
                }
                if let Some(token) = token
                    && header.trim().eq_ignore_ascii_case(&format!("authorization: bearer {token}"))
                {
                    authorised = true;
                }
            }
            let (status, body) = match routes.get(&path) {
                Some(body) if authorised => ("200 OK", body.clone()),
                _ => ("404 Not Found", b"{\"message\":\"Not Found\"}".to_vec()),
            };
            let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            stream.write_all(head.as_bytes()).ok();
            stream.write_all(&body).ok();
        }
    });
    address
}

/// A published sample set: the stub's routes for version 2.
fn published(dir: &Path) -> (HashMap<String, Vec<u8>>, Manifest) {
    let set = dir.join("set");
    sample(&set);
    let (zip, manifest) = pack(&set, &dir.join("release"), 2).unwrap();
    let listing = json!([release("v0.1.0", false), release("sample-set-v1", false), release("sample-set-v2", false)]);
    let mut routes = HashMap::new();
    routes.insert("/repos/fc/sample/releases?per_page=100".to_string(), listing.to_string().into_bytes());
    routes.insert("/repos/fc/sample/releases/assets/21".to_string(), std::fs::read(zip).unwrap());
    routes.insert(
        "/repos/fc/sample/releases/assets/22".to_string(),
        std::fs::read(dir.join("release").join(manifest_name(2))).unwrap(),
    );
    (routes, manifest)
}

#[test]
fn downloads_checks_caches_and_unpacks_the_sample() {
    let dir = tempfile::tempdir().unwrap();
    let (routes, manifest) = published(dir.path());
    let source = Source { api: stub(routes, Some("tok")), repo: "fc/sample".into() };
    let cache = Cache::new(dir.path().join("cache"));

    assert!(matches!(latest(&source, None), Err(FetchError::NeedsSignIn)), "private: sign in first");
    assert!(matches!(fetch(&source, None, &cache, &|_, _| {}), Err(FetchError::NeedsSignIn)));

    let seen = std::sync::Mutex::new(Vec::new());
    let fetched = fetch(&source, Some("tok"), &cache, &|done, total| seen.lock().unwrap().push((done, total))).unwrap();
    assert_eq!(fetched.manifest, manifest);
    assert!(fetched.offline.is_none());
    assert_eq!(seen.lock().unwrap().last(), Some(&(manifest.size, manifest.size)));
    assert_eq!(cache.newest().unwrap().0.version, 2);

    let dest = dir.path().join("Documents/MTG Sets/Sample Set");
    std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
    assert_eq!(install(&fetched, &dest, true).unwrap(), 4);
    assert_eq!(marked(&dest).unwrap().version, 2);
    assert_eq!(local_copy(dest.parent().unwrap()), Some(dest.clone()));

    // Offline (nothing listens there): the cached zip still resets.
    let gone = Source { api: "http://127.0.0.1:9".into(), repo: "fc/sample".into() };
    let again = fetch(&gone, Some("tok"), &cache, &|_, _| {}).unwrap();
    assert!(matches!(again.offline, Some(FetchError::Offline(_))));
    assert_eq!(again.manifest.version, 2);
    let empty = Cache::new(dir.path().join("no-cache"));
    assert!(matches!(fetch(&gone, None, &empty, &|_, _| {}), Err(FetchError::Offline(_))));
}

#[test]
fn incomplete_or_damaged_transfers_never_enter_the_cache() {
    for failed in ["missing", "corrupt", "wrong-version"] {
        let dir = tempfile::tempdir().unwrap();
        let (mut routes, mut manifest) = published(dir.path());
        let meta = "/repos/fc/sample/releases/assets/22";
        match failed {
            "missing" => {
                routes.remove(meta);
            }
            "corrupt" => {
                routes.get_mut("/repos/fc/sample/releases/assets/21").unwrap().push(0);
            }
            _ => {
                manifest.version += 1;
                routes.insert(meta.into(), serde_json::to_vec(&manifest).unwrap());
            }
        }
        let source = Source { api: stub(routes, None), repo: "fc/sample".into() };
        let cache = Cache::new(dir.path().join("cache"));
        assert!(fetch(&source, None, &cache, &|_, _| {}).is_err(), "{failed}");
        assert_eq!(std::fs::read_dir(cache.dir).unwrap().count(), 0, "{failed}");
    }
}

#[test]
fn a_public_release_needs_no_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let (routes, manifest) = published(dir.path());
    let source = Source { api: stub(routes, None), repo: "fc/sample".into() };
    assert_eq!(latest(&source, None).unwrap().version, 2);
    let cache = Cache::new(dir.path().join("cache"));
    assert_eq!(fetch(&source, None, &cache, &|_, _| {}).unwrap().manifest, manifest);
    let missing = Source { repo: "fc/nothing".into(), ..source };
    assert!(matches!(latest(&missing, None), Err(FetchError::NeedsSignIn)));
    assert!(latest(&missing, Some("tok")).unwrap_err().to_string().contains("fc/nothing"));
}

#[test]
fn reads_the_source_repository() {
    assert_eq!(Source::github("fc-io/mtg-sample-set").repo, "fc-io/mtg-sample-set");
    assert_eq!(Source::github(" https://github.com/fc-io/mtg-sample-set.git ").repo, "fc-io/mtg-sample-set");
}

/// A checkout of this repository in `dir`, as far as telling one goes,
/// with its sample set; the sample's folder.
fn checkout_with_sample(dir: &Path) -> std::path::PathBuf {
    let repo = dir.join("checkout");
    write(&repo, "crates/app/Cargo.toml", "[package]\nname = \"app\"\n\n[[bin]]\nname = \"mtg-ai-set-creator\"\n");
    let root = repo.join("examples/sample-set");
    sample(&root);
    card::platform::canonical_or_same(&root)
}

#[test]
fn a_checkouts_sample_is_told_apart_from_other_folders_named_so() {
    use super::checkout::{is_checkout, is_checkout_sample, sample_of};
    let dir = tempfile::tempdir().unwrap();
    let ours = checkout_with_sample(dir.path());
    let repo = ours.parent().unwrap().parent().unwrap();
    assert!(is_checkout(repo) && is_checkout_sample(&ours));
    // The sample, a folder in it, and the checkout or examples/ around it.
    for asked in [ours.clone(), ours.join("card"), ours.join("card/../card art"), repo.join("examples"), repo.into()] {
        assert_eq!(sample_of(&asked), Some(ours.clone()), "{asked:?}");
    }
    // Still told once deleted (a recent set or a Play Mode set may name it).
    std::fs::remove_dir_all(&ours).unwrap();
    assert!(is_checkout_sample(&ours));

    // A set named sample-set elsewhere, or a Rust project that isn't this
    // app, opens as it is.
    let mine = dir.path().join("mine/examples/sample-set");
    sample(&mine);
    let other = dir.path().join("other");
    write(&other, "crates/app/Cargo.toml", "[package]\nname = \"app\"\n\n[[bin]]\nname = \"something-else\"\n");
    sample(&other.join("examples/sample-set"));
    for folder in [mine.clone(), other.join("examples/sample-set"), dir.path().join("sample-set")] {
        assert!(!is_checkout_sample(&folder) && sample_of(&folder).is_none(), "{folder:?}");
    }
    assert_eq!(sample_of(&other), None);
}

#[test]
fn a_copy_from_a_checkout_holds_what_a_release_would_and_is_the_apps_copy() {
    let dir = tempfile::tempdir().unwrap();
    let sample = checkout_with_sample(dir.path());
    let sets = dir.path().join("MTG Sets");
    // A set of the person's own named so stays theirs.
    write(&sets, "Sample Set/set.toml", "name = \"Mine\"\n");
    let copy = checkout::copy(&sample, &sets).unwrap();
    assert_eq!(copy, sets.join("Sample Set 2"));
    assert_eq!(files(&copy).unwrap(), files(&sample).unwrap());
    assert!(!copy.join("export").exists() && !copy.join(".mtg/history.git").exists());
    let manifest = marked(&copy).unwrap();
    assert_eq!((manifest.version, manifest.files), (checkout::FROM_CHECKOUT, 4));
    assert_eq!((manifest.set_code.as_str(), manifest.set_name.as_str()), ("SMP", "Sample Set"));
    assert_eq!(local_copy(&sets), Some(copy));
    assert!(!sets.join("Sample Set 2.partial").exists());
    // Nothing was written in the checkout.
    assert!(!sample.join(".mtg/sample.json").exists());
    // A folder that isn't a set (the sample deleted) makes no copy.
    assert!(checkout::copy(&dir.path().join("nothing"), &sets).is_err());
}
