# The sample set

The sample set (`examples/sample-set` in this repository: every preview
card, their art, print runs and boosters) isn't stored in the app. The
app downloads it when asked, so there is always an untouched original to
go back to.

## In the app

- **File ▸ Open Sample Set** (also in the set switcher, `⌃R`, and the
  command palette): opens your copy, `~/Documents/MTG Sets/Sample Set`.
  The first time, it downloads the newest published sample set, checks
  it, unpacks it there and opens it. If a folder of that name is already
  there (and isn't the app's copy), the copy goes in `Sample Set 2`, `3`,
  and so on. When your copy is older than the newest published one, the
  app offers **Get the New Sample Set** (in the background; nothing waits
  for it); **Not Now** doesn't offer that version again.
- **File ▸ Reset Sample Set…**: asks first (saying where your copy will
  go), then downloads (or takes from the cache) a fresh copy, renames
  your copy, with any changes and its history, to **`Sample Set (before
  reset YYYY-MM-DD)`** beside it (today's date; ` 2`, ` 3`, … when that
  is taken), and puts the fresh one at the usual path and opens it.
  Nothing is lost: the old copy stays in Open Recent and the set switcher
  under that name (its `set.toml` is renamed to match), and it becomes a
  set of your own (no longer the app's copy), so Open Sample Set and the
  next Reset leave it alone; delete it when you no longer want it.
  **Get the New Sample Set** does the same.
- **File ▸ New Set from Sample…**: a fresh copy under the name you type,
  in `~/Documents/MTG Sets/<name>` (`<name> 2`, `3`… if that's taken;
  the dialog shows where), its `set.toml` named so; it's a set of your
  own, not the app's copy, so Reset leaves it alone.

The dialog shows the download's progress (**Hide** lets it carry on in
the status bar) and says plainly what went wrong:

- **Sign in with GitHub to download the sample set**: shown when the
  sample's repository is private (Settings ▸ Sample Set ▸ Repository
  pointing at one), so only people with access can download it; the
  default repository is public and needs no sign-in. **Sign In with
  GitHub…** opens the sign-in
  ([github.md](github.md#sign-in)); once you're in, the download starts
  again by itself.
- **Couldn't reach GitHub…**: offline. If a sample was downloaded before,
  it is used instead (the status bar says "offline: from the copy
  downloaded before"), so a reset works offline after the first download.
- A damaged download (its SHA-256 doesn't match the manifest) is thrown
  away; **Try Again** downloads it again.

Developers running from a checkout (`script/run`, or the binary with no
folder and no recent set) still open `examples/sample-set` itself. The
installed app with no recent set and no downloaded copy starts a new set
in `~/Documents/MTG Sets/My Set`.

## Where things are

| What | Where |
| --- | --- |
| Your copy | `~/Documents/MTG Sets/Sample Set` (its `.mtg/sample.json` marks it as the app's copy and says which version it is) |
| Copies kept by Reset | `~/Documents/MTG Sets/Sample Set (before reset YYYY-MM-DD)` |
| Downloaded zips | `~/Library/Caches/mtg-ai-set-creator/sample/mtg-sample-set-<N>.zip` and `.json` |
| The source | the `sample-set-v<N>` releases of the `sample.repo` setting's repository |

## The source repository

Settings (`⌘,`) ▸ Sample Set ▸ **Repository** (`sample.repo` in
`settings.toml`, `MTG_SAMPLE_REPO` in the environment; default
`fc-io/mtg-ai-set-creator`) says where to download from:

```toml
[sample]
repo = "fc-io/mtg-sample-set"
```

The app lists the repository's releases through the GitHub API, takes the
newest `sample-set-v<N>` by number (not date; drafts and the app's own
releases are skipped), downloads its manifest and zip together by asset id, and
sends the signed-in GitHub token with the requests when there is one (to
the API only: the redirect to GitHub's storage doesn't get it). The
two files enter the cache only after the checksum passes. The default
repository is public, so anyone can download without signing in.
From a private repository only collaborators can; without a token GitHub
answers 404, which the app takes as "sign in". To publish elsewhere:
`MTG_SAMPLE_REPO=<owner>/<repo> script/publish-sample`, and point the
setting (or its default, `sync::sample::DEFAULT_REPO`) there.

## Publishing

**When you change `examples/sample-set`, run `script/publish-sample` after
pushing**, so the downloadable sample stays current.

```bash
script/package-sample            # target/sample-set/mtg-sample-set-<next>.zip and .json
script/package-sample 3 /tmp/out # version 3, elsewhere
script/publish-sample            # package and publish the next version, unless nothing changed
script/publish-sample 3          # (re)upload version 3's assets
```

`script/package-sample` zips every file of `examples/sample-set` except
`.mtg/` (history, caches, archive), `export/`, `.git`, `.DS_Store` and
`*.partial`, at the zip's top (no enclosing folder), sorted and dated
1980-01-01, so the same files make the same zip byte for byte. Images go
in stored; text is deflated. Beside the zip goes its manifest (not in the
zip, since it holds the zip's checksum):

```json
{
  "set_code": "SMP",
  "set_name": "Sample Set",
  "version": 1,
  "files": 293,
  "size": 50710676,
  "sha256": "…the zip's SHA-256…",
  "content_sha256": "…the files' SHA-256 (paths and contents), the same whatever the version…"
}
```

`script/publish-sample` (needs `gh`, signed in with push access) refuses
while `examples/sample-set` has uncommitted changes, finds the newest
`sample-set-v<N>` release, packages version N+1 and compares its
`content_sha256` with release N's: the same files publish nothing, so it
is safe to run again. Otherwise it creates the release `sample-set-v<N+1>`
(tagged at the pushed commit, not marked as the repository's latest
release) with the zip and the manifest as its assets. Given a version, it
replaces that release's assets (`--clobber`) or creates it.

Both scripts run `mtg-sample` (`crates/sync/src/bin/mtg-sample.rs`), which
builds from the `sync` crate alone, without GPUI. There is no CI workflow
for publishing: it is one command after a push, and a workflow would have
to build on every sample change.

## Code

- `crates/sync/src/sample/` (no GPUI): `pack.rs` (zip, unzip, checksums),
  `release.rs` (picking the newest sample release), `fetch.rs` (listing,
  downloading with progress through `curl`, the cache, offline fallback,
  installing), `mod.rs` (the manifest, the copy's marker, "Sample Set 2"
  and "Sample Set (before reset …)" naming). Tested in `tests.rs`, the download against a local HTTP stub
  standing in for the GitHub API (private and public).
- `crates/app/src/workspace/sample.rs`: the commands, the background
  download and swapping the copy (the old one kept beside it); `crates/app/src/sample_dialog.rs`: the
  dialog.
