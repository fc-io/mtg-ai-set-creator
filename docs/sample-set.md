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
- **File ▸ Reset Sample Set…**: asks first, then downloads (or takes from
  the cache) a fresh copy, moves your copy, with any changes, **to the
  macOS Trash**, and puts the fresh one in its place. Nothing is lost:
  the old copy, history and all, can be put back from the Trash. (Moving
  the folder to the Trash was simpler and safer than archiving the whole
  copy inside the new one: the archive is per set and per file.)
- **File ▸ New Set from Sample…**: a fresh copy under a name and folder
  you pick (its `set.toml` takes the folder's name); it's a set of your
  own, not the app's copy, so Reset leaves it alone.

The dialog shows the download's progress (**Hide** lets it carry on in
the status bar) and says plainly what went wrong:

- **Sign in with GitHub to download the sample set**: the sample is
  published in a private repository, so only people with access can
  download it. **Sign In with GitHub…** opens the sign-in
  ([github.md](github.md#sign-in)); once you're in, the download starts
  again by itself.
- **Couldn't reach GitHub…**: offline. If a sample was downloaded before,
  it is used instead (the status bar says "offline: from the copy
  downloaded before"), so a reset works offline after the first download.
- A damaged download (its SHA-256 doesn't match the manifest) is thrown
  away; **Try Again** downloads it again.

Developers running from a checkout (`script/run`, or the binary with no
folder and no recent set) still open `examples/sample-set` itself.

## Where things are

| What | Where |
| --- | --- |
| Your copy | `~/Documents/MTG Sets/Sample Set` (its `.mtg/sample.json` marks it as the app's copy and says which version it is) |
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
releases are skipped), downloads its manifest and zip by asset id, and
sends the signed-in GitHub token with the requests when there is one (to
the API only: the redirect to GitHub's storage doesn't get it). A
collaborator on a private repository can download; nobody else can, and
without a token GitHub answers 404, which the app takes as "sign in". If
the source repository is ever public, or the sample moves to a public one
(a dedicated `fc-io/mtg-sample-set`, say, created by its owner), anyone
can download it without signing in and no code changes: publish there
with `MTG_SAMPLE_REPO=fc-io/mtg-sample-set script/publish-sample` and make
that the setting's default (`sync::sample::DEFAULT_REPO`).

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
  naming). Tested in `tests.rs`, the download against a local HTTP stub
  standing in for the GitHub API (private and public).
- `crates/app/src/workspace/sample.rs`: the commands, the background
  download and swapping the copy; `crates/app/src/sample_dialog.rs`: the
  dialog.
