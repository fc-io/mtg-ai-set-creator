# Automatic updates: status and rollout

Where the automatic updates stand, what is left, and the steps to turn
them on. How they work and the exact commands are in
[production-builds.md](production-builds.md#automatic-updates); this page
is the checklist.

## Status

Built and in `main`, **switched off** in every build so far:

- **About** (and `--version`) shows the version, the release tag, commit,
  build date, channel, platform and whether updates are on; Copy details puts it
  on the clipboard as one line for bug reports.
- **Updates** with [Velopack](https://docs.velopack.io): the app checks at
  launch and every 6 hours, downloads in the background, and installs when
  it quits (or at once from the status bar's "Update ready: vX · installs
  on restart", reopening the same set). It never restarts by itself.
  Settings ▸ Updates: Channel (Stable or Beta) and "Install updates
  automatically" (on by default); Help ▸ Check for Updates….
- **Release workflow**: packs the macOS and Windows apps for Velopack
  (update package, feed, `Setup.exe` / `Setup.pkg`) next to the `.dmg`,
  `.zip` and `.tar.gz`, and signs them when the signing secrets exist.
- **Tested**: a whole update on macOS from a local feed (found,
  downloaded, "Update ready", replaced on quit, restart into it on the
  same set); the Windows build and tests on CI.

Until it's switched on, users see only About and Settings ▸ Updates
("Automatic updates start with the first public release").

## What's left

Needs Fredrik (accounts, money or a decision):

- [ ] **Make the releases public**: the repository public, or the
  releases in a separate public repository (then set its address as
  `DEFAULT_REPO` in `crates/app/src/updates/feed.rs`). Velopack reads the
  releases through GitHub's API without a login.
- [ ] **macOS signing**: Apple Developer Program, Developer ID
  Application and Installer certificates, an App Store Connect API key,
  7 repository secrets ([checklist](production-builds.md#signing-setup-macos)).
- [ ] **Windows signing**: Azure Artifact Signing (about 10 USD a month,
  identity validation can take days) and 6 secrets, or an OV/EV
  certificate and 2 secrets ([checklist](production-builds.md#signing-setup-windows)).

Not yet proven (the first release with updates on does it):

- [ ] The release workflow's Velopack steps on CI: `Setup.exe`, the
  `.pkg`, the feeds uploaded to the release.
- [ ] Signing and notarising through Velopack with the real secrets.
- [ ] An update on Windows from one release to the next.

Later (not needed to start):

- [ ] Delta packages (smaller downloads; each update is the whole app now).
- [ ] The `.dmg` and `.zip` copies updating themselves (only installed
  copies do).
- [ ] An update of the Linux AppImage from one release to the next
  (packed by the release since v0.1.5-beta.8's successor, channels
  `linux-*` and `linux-arm64-*`; the `.deb` and `.rpm` update through the
  package manager).
- [ ] The Windows `.zip`'s `.exe` signed too (only the installer and the
  update package are).

## Turning it on

In this order:

1. Make the releases public and set up signing (above).
2. Flip the switch, a repository variable the release workflow passes to
   the build (no code change):

   ```bash
   gh variable set MTG_UPDATES_ENABLED -R fc-io/mtg-ai-set-creator --body 1
   ```

3. Bump the version in `Cargo.toml`, tag a **plain** `vX.Y.Z` and push the
   tag ([Cutting a release](production-builds.md#cutting-a-release)).
4. Check the release: `Setup.exe`, `Setup.pkg`, the `*-full.nupkg` files
   and `releases.osx-stable.json` / `releases.win-stable.json` are among
   its downloads; install it with `Setup.exe` on Windows and the `.pkg` on
   macOS; About says "updates on, stable channel". The macOS app opens
   without the "could not verify" warning, Windows without "Windows
   protected your PC".
5. Prove an update: cut the next release (`vX.Y.Z+1`) and wait for (or
   Help ▸ Check for Updates…) "Update ready" on both machines, quit, and
   About shows the new version.
6. Tell users (README): install once with `Setup.exe` / the `.pkg`; from
   then on the app updates itself.

## Releasing once it's on

- **Stable**: a plain tag (`v0.2.0`) reaches everyone on Stable.
- **Beta**: a tag with a `-` (`v0.2.0-rc.1`) is a pre-release and reaches
  only those on Beta. Marking a pre-release as the latest release on
  GitHub (as v0.1.4-beta.2 was) does **not** reach Stable: its update
  files stay in the beta channel. Release it again under a plain tag.
- Users of the `.dmg` or `.zip` don't get updates; point them to the
  installers.

## Using it

- **Users**: nothing to do after installing with `Setup.exe` / the `.pkg`.
  "Update ready" in the status bar means the next quit installs it (or
  click it to restart now). Settings ▸ Updates switches to Beta or turns
  automatic installing off (then the status bar says "Update available"
  and a click downloads it).
- **Bug reports**: About ▸ Copy details, and paste the line.

## Testing without a release

`MTG_UPDATE_FEED` points any build at a local feed folder (or a URL or a
GitHub repository) and turns updates on, so the whole loop runs on one
Mac: [Testing updates](production-builds.md#testing-updates).
`MTG_UPDATE_TOKEN` passes a GitHub token for a private repository
([cli.md](cli.md)). The packer (`vpk`) and the .NET SDK it needs are
installed in `~/.dotnet` on the build Mac.
