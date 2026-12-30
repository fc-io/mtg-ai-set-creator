//! The sample set's source, `examples/sample-set` in a checkout of this
//! repository: the files every `sample-set-v<N>` release is packaged from
//! (`docs/sample-set.md`) and that the tests read, so the app never opens,
//! writes in, renames or deletes it. [`sample_of`] tells such a folder, in
//! any checkout or worktree (not only the one a build came from); the app
//! opens its copy of the Sample Set instead, which [`copy`] makes from the
//! checkout when there is none yet (no download, so offline too).

use std::path::{Path, PathBuf};

use anyhow::Context as _;

use super::{FOLDER_NAME, Manifest};

/// What a copy made from a checkout is marked as ([`super::marked`]): not
/// a release (they start at 1), so Reset Sample Set… replaces it with the
/// newest one, and no newer one is offered for it (the checkout may well
/// be newer than any release).
pub const FROM_CHECKOUT: u32 = 0;

/// Whether `dir` is a checkout of this repository: its `crates/app` builds
/// the `mtg-ai-set-creator` binary, as it has since the first commit (the
/// sample set came with it).
pub fn is_checkout(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("crates").join("app").join("Cargo.toml"))
        .is_ok_and(|text| text.contains("name = \"mtg-ai-set-creator\""))
}

/// Whether `dir` is a checkout's `examples/sample-set`, there or not (a
/// recent set or a Play Mode set may name one that was deleted).
pub fn is_checkout_sample(dir: &Path) -> bool {
    let named = |dir: Option<&Path>, name: &str| {
        dir.and_then(Path::file_name).and_then(|own| own.to_str()).is_some_and(|own| own.eq_ignore_ascii_case(name))
    };
    named(Some(dir), "sample-set")
        && named(dir.parent(), "examples")
        && dir.parent().and_then(Path::parent).is_some_and(is_checkout)
}

/// The checkout's sample that opening `dir` as a set would reach: `dir`
/// itself, a folder in it, or the checkout or its `examples/` around it
/// (whose file tree could rename or delete it).
pub fn sample_of(dir: &Path) -> Option<PathBuf> {
    let dir = card::platform::canonical_or_same(dir);
    let inside = dir.ancestors().find(|folder| is_checkout_sample(folder)).map(Path::to_path_buf);
    inside.or_else(|| {
        [dir.join("sample-set"), dir.join("examples").join("sample-set")]
            .into_iter()
            .find(|folder| is_checkout_sample(folder))
    })
}

/// Makes the app's copy of the Sample Set in `parent` (as "Sample Set",
/// else "Sample Set 2", … as a download does) from the checkout's sample
/// at `sample`: the files a release would hold ([`super::pack::files`]: no
/// `.mtg/` or `export/`), in a `.partial` folder renamed once whole, marked
/// as [`FROM_CHECKOUT`]. Its folder.
pub fn copy(sample: &Path, parent: &Path) -> anyhow::Result<PathBuf> {
    let names = super::pack::files(sample)?;
    std::fs::create_dir_all(parent).with_context(|| format!("couldn't make {}", parent.display()))?;
    let dest = super::free_folder(parent, FOLDER_NAME);
    let name = dest.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let partial = dest.with_file_name(format!("{name}.partial"));
    if partial.exists() {
        std::fs::remove_dir_all(&partial)?;
    }
    for rel in &names {
        let to = partial.join(rel);
        if let Some(folder) = to.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::copy(sample.join(rel), &to).with_context(|| format!("couldn't copy {rel}"))?;
    }
    let manifest = Manifest {
        set_code: super::pack::set_field(sample, "code"),
        set_name: super::pack::set_field(sample, "name"),
        version: FROM_CHECKOUT,
        files: names.len(),
        size: 0,
        sha256: String::new(),
        content_sha256: String::new(),
    };
    super::mark(&partial, &manifest)?;
    std::fs::rename(&partial, &dest).with_context(|| format!("couldn't make {}", dest.display()))?;
    Ok(dest)
}
