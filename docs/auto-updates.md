# Automatic updates: status and rollout

Where the automatic updates stand, what is left, and how releases reach
users. How they work and the exact commands are in
[production-builds.md](production-builds.md#automatic-updates); this page
is the checklist.

## Status

**On for Stable since
[v0.1.6](https://github.com/fc-io/mtg-ai-set-creator/releases/tag/v0.1.6),
and for Beta since
[v0.1.5-beta.9](https://github.com/fc-io/mtg-ai-set-creator/releases/tag/v0.1.5-beta.9)
(the macOS builds signed and notarized since v0.1.5-beta.12; Windows
unsigned).** The switch is the repository variable
`MTG_UPDATES_ENABLED`, set to `1` (it was `beta`, pre-releases only,
until v0.1.6; `feed::enabled_at_build`). Stable's builds before v0.1.6
(v0.1.5, built as v0.1.5-beta.8, and older) have them off and say "off
in this build"; their users install v0.1.6 once with its stable
installer.

- **About** (and `--version`) shows the version, the release tag, commit,
  build date, channel, platform and whether updates are on ("updates on,
  beta channel, from https://github.com/fc-io/mtg-ai-set-creator"); Copy
  details puts it on the clipboard as one line for bug reports.
- **Updates** with [Velopack](https://docs.velopack.io): the app checks at
  launch and every 6 hours, downloads in the background, and installs when
  it quits (or at once from the status bar's "Update ready: vX · installs
  on restart", reopening the same set). It never restarts by itself.
  Settings ▸ Updates: Channel (Stable or Beta; a beta build starts on
  Beta, a stable one on Stable) and "Install updates automatically" (on by
  default); Help ▸ Check for Updates…; `mtg-ai-set-creator update`
  without the window ([cli.md](cli.md#update)).
- **Release workflow**: packs the macOS, Windows and Linux (x86_64,
  aarch64) apps for Velopack (update package, feed, `Setup.exe`,
  `Setup.pkg`, the AppImage) next to the `.dmg`, `.zip`, `.tar.gz`, `.deb`
  and `.rpm`, and signs them when the signing secrets exist (none yet).

## Proven

- [x] The release workflow's Velopack steps on CI: `Setup.exe`, the
  `.pkg`, the AppImages, the feeds (`releases.{osx,win,linux,linux-arm64}-beta.json`)
  uploaded to the release (v0.1.5-beta.9).
- [x] An update from one release to the next, installed with its
  installer on a clean machine: v0.1.5-beta.9 to v0.1.5-beta.10,
  v0.1.5-beta.10 to v0.1.5-beta.11 and v0.1.5-beta.11 to v0.1.5-beta.12
  (on macOS an unsigned install to the signed, notarized one) on
  Windows, macOS (installed for the user) and Linux (x86_64 and aarch64)
  by the [Update test](#the-update-test)
  ([beta 10](https://github.com/fc-io/mtg-ai-set-creator/actions/runs/48950638844),
  [beta 11](https://github.com/fc-io/mtg-ai-set-creator/actions/runs/48973125540),
  [beta 12](https://github.com/fc-io/mtg-ai-set-creator/actions/runs/49056864460)),
  and on a Mac with `script/update-test --expand`. Each found the new beta in
  the GitHub feed, downloaded it, had it installed when the command
  ended (the `.app` swapped, `current` replaced, the AppImage moved over),
  started as the new beta with updates still on, left `settings.toml` and
  `recent.toml` byte for byte, and then found itself up to date.
- [x] The macOS `.pkg` installs for the user only: the release
  workflow's macOS job checks every `.pkg` it builds with
  `script/check-pkg`: Installer offers only `CurrentUserHomeDirectory`,
  and `installer -target CurrentUserHomeDirectory` without sudo puts the
  user's app in `~/Applications`, where it runs and Launch Services and
  Spotlight find it
  ([run](https://github.com/fc-io/mtg-ai-set-creator/actions/runs/48956056087)).
- [ ] macOS installed for all users (only with beta 10's `.pkg` and
  before): beta 9 and 10 can't update such an install (below); from
  beta 11 the updater asks for an administrator's password, which CI
  can't answer, so that is untested.
- [x] Updates through a proxy that inspects TLS, its CA in the system's
  store, on Linux, macOS and Windows; failing without it, and failing
  in beta 9's own app even with it, by the
  [TLS proxy test](#the-tls-proxy-test)
  ([run](https://github.com/fc-io/mtg-ai-set-creator/actions/runs/48957192110));
  again with beta 11 built from its tag, updating from beta 10 to the
  published beta 11
  ([run](https://github.com/fc-io/mtg-ai-set-creator/actions/runs/48973127460)).
- [x] Version order: Velopack and the app compare versions as semver, so
  `0.1.5-beta.10` is newer than `0.1.5-beta.9` (numbers, not text), and
  a plain `0.1.5` newer than all its betas
  (`feed::tests::versions_order_as_semver`).

## Networks that inspect HTTPS

Updates trust the certificates the operating system trusts, as browsers
do (`crates/app/src/updates/https.rs`): the Keychain on macOS, the
certificate store on Windows, the CA bundle on Linux (`/etc/ssl/certs`,
`/etc/pki/…`), through `rustls-platform-verifier`. So they work behind a
proxy that inspects TLS (a company's or school's network, an antivirus
scanning HTTPS) wherever the browser does, since those install their
root certificate in the system. Velopack's own requests trust only the
Mozilla roots built into it, and failed there ("invalid peer
certificate: UnknownIssuer"; beta 10 and before), so the app fetches the
feed and the packages itself (`updates/source.rs`, as Velopack's GitHub
and web sources) and Velopack only checks and installs them; its updater
(`Update.exe`, `UpdateMac`, `UpdateNix`) makes no requests.

- `HTTPS_PROXY` / `ALL_PROXY` / `NO_PROXY` choose the proxy, and on
  Windows the system's proxy setting too (not a PAC script).
- `SSL_CERT_FILE` or `SSL_CERT_DIR` (PEM) replace the system's
  certificates, as in OpenSSL and curl; `update` says which it trusts
  ("HTTPS trusts the system's certificates").
- A Linux without a CA bundle (no `ca-certificates`) falls back to the
  built-in Mozilla roots.

The [TLS proxy test](#the-tls-proxy-test) proves it on every platform.

## Unsigned: what users see

- **Windows**: SmartScreen's "Windows protected your PC" when they run
  `Setup.exe` (More info ▸ Run anyway). Updates install without asking:
  Velopack's updater replaces `%LocalAppData%\MtgAiSetCreator\current`.
- **macOS**: signed and notarized since v0.1.5-beta.12 (the app, the
  `.dmg` and the `.pkg`; [production-builds.md](production-builds.md#signing)),
  so Gatekeeper accepts a download and the bundle's seal verifies. An
  unsigned build (an older release, or one built without the secrets):
  the downloaded `.pkg` is quarantined, so Gatekeeper refuses
  it at first (right-click ▸ Open, or Privacy & Security ▸ Open Anyway).
  The app it installs isn't quarantined (Installer doesn't quarantine its
  payload), and neither is an update: Velopack downloads it itself and
  swaps the bundle in place (`renamex_np`), so there is no Gatekeeper
  check after the first install. The bundle is ad hoc signed, and its
  seal doesn't verify after vpk adds its files (`codesign --verify` says
  "a sealed resource is missing or invalid"); that only matters to
  Gatekeeper, which never looks. The bundle keeps its name (the one
  `--packTitle` gave it, so a beta's `.app` is "Card Set Creator.app"
  too, which the menu bar, the Finder and the Dock show as "Card Set
  Creator (Beta)"; [production-builds.md](production-builds.md#the-apps-name)): an install
  from beta 7 or before would stay "MTG AI Set Creator.app", but those
  don't update, and beta 9's installer puts "Card Set Creator.app" next to
  it (delete the old one).
- **macOS, where it goes**: the `.pkg` installs for the user only, in
  `~/Applications/Card Set Creator.app` (the user's), without a password,
  and updates install silently. Velopack's `.pkg` would also offer
  "Install for all users" (`/Applications`, owned by root), with no
  option against it, so `script/pack-velopack` turns that off in the
  `.pkg`'s Distribution (`<domains enable_localSystem="false" …>`);
  Installer then offers only "Install for me only" (an administrator can
  still force `/Applications` from Terminal with `sudo installer -target
  /`, which isn't held to the domains). Launch Services and Spotlight find
  the app in `~/Applications` as they do in `/Applications`, so it is in
  Launchpad (Apps in macOS 26) and Spotlight.
  The cost: each account on a Mac installs its own copy. Older `.pkg`s
  (beta 10 and before) offered both. An install for all users can't be
  replaced by the user: beta 9 and 10 ran the updater silently, so it
  gave up at every quit ("Not allowed to ask for elevated permissions
  because --silent flag is set") and those installs never update; their
  users install the newest beta with its `.pkg` (it goes to
  `~/Applications`) and delete `/Applications/Card Set Creator.app`.
  From beta 11 the updater runs silently only when the user can write the
  bundle and its folder (`updates::silent_install`), so an install still
  in `/Applications` asks for an administrator's password once per update
  (macOS's own dialog, through `osascript`). An updated bundle is the
  user's, mode `700` (Velopack's temporary folder), which is fine in
  `~/Applications`.
- **Linux**: nothing to approve; the AppImage is replaced in place (`mv`),
  so it has to be somewhere the user can write (not `/opt` or
  `/usr/local/bin`, where Velopack asks for a password with `pkexec`).

## What's left

Needs the maintainer (accounts, money or a decision):

- [ ] **macOS signing**: Apple Developer Program,
  Developer ID Application and Installer certificates, an App Store
  Connect API key, the repository secrets
  ([checklist](production-builds.md#signing-setup-macos)). Then the
  `.pkg` opens without a warning and the app is notarized.
- [ ] **Windows signing**: Azure Artifact Signing (about 10 USD a month,
  identity validation can take days) and 6 secrets, or an OV/EV
  certificate and 2 secrets ([checklist](production-builds.md#signing-setup-windows)).
- [x] **Stable**: `MTG_UPDATES_ENABLED` is `1` since v0.1.6, so Stable's
  builds update themselves too; its users install v0.1.6 once with the
  stable installer.

Later (not needed to start):

- [ ] Delta packages (smaller downloads; each update is the whole app,
  85 to 92 MB).
- [ ] The `.dmg`, `.zip` and `.tar.gz` copies updating themselves (only
  installed copies do; Velopack can't update a copy it didn't install).
  They [say when one is out](#copies-that-dont-update-themselves) and
  offer the installer.
- [ ] The Windows `.zip`'s `.exe` signed too (only the installer and the
  update package would be).
- [ ] Velopack's GitHub source reads the newest 10 releases, sample-set
  releases included: a channel's newest release must be among them.

## Releasing

- **Beta**: a tag with a `-` (`v0.1.6-beta.1`) is a pre-release, built
  with updates on; it reaches everyone on Beta (and installed from a beta
  release) within 6 hours of their next launch. Never mark one as Latest:
  the README's download links follow Latest.
- **Stable**: a plain tag (`v0.1.6`) reaches everyone on Stable, once
  Stable's builds have updates on (above). Beta users get it too, when it
  is newer than their beta (`0.1.6` is newer than `0.1.6-beta.3`).
  Marking a pre-release as the latest release on GitHub (as
  v0.1.5-beta.8 was, for v0.1.5) does **not** reach Stable: its update
  files stay in the beta channel. Release it again under a plain tag.
- Users of the `.dmg`, `.zip`, `.tar.gz`, `.deb` or `.rpm` don't get
  updates installed, but their app tells them when a new version is out
  and links to its installer (or package): [below](#copies-that-dont-update-themselves).

## Using it

- **Users**: install once with `Setup.exe`, the `.pkg` (into
  `~/Applications`) or the AppImage; then nothing to do. "Update ready" in the status
  bar means the next quit installs it (or click it to restart now).
  Settings ▸ Updates switches channel or turns automatic installing off
  (then the status bar says "Update available" and a click downloads it).
  Users of beta 5 to 8 (and v0.1.5) install the newest beta once this
  way: their builds have updates off.
- **Bug reports**: About ▸ Copy details, and paste the line.

## Copies that don't update themselves

Velopack only updates a copy its installer installed. Every other copy
(the Windows `.zip`, the `.dmg`'s app dragged to Applications, the Linux
`.tar.gz`, and the `.deb` and `.rpm`) still looks for a new version, so
nobody is left behind, from the first release after v0.1.6 (older
copies say "not installed by the installer: updates off"):

- **When**: at launch and every 6 hours, as installed copies do, unless
  Settings ▸ Updates ▸ Check for updates is off (`[updates] check`,
  `MTG_CHECK_UPDATES`; it turns off the automatic checks in installed
  copies too). Help ▸ Check for Updates… always looks.
- **What**: the same feed as an installed copy (the GitHub releases'
  `releases.<channel>.json` for the Settings' channel, Beta looking in
  Stable too), through the same HTTPS agent and the system's
  certificates (`updates/notice.rs`, `updates/source.rs`). This copy's
  version is its release tag's (a beta's Cargo version is the plain one).
- **What it shows**: "vX.Y.Z is available" in the status bar. A click
  opens "Card Set Creator vX.Y.Z is available" with **Download
  Installer** (the browser downloads this platform's installer from that
  release: `MtgAiSetCreator-win-<channel>-Setup.exe`,
  `MtgAiSetCreator-osx-<channel>-Setup.pkg` on Apple silicon, the
  AppImage for the architecture), **Release Notes** (the release's page)
  and **Later**. A `.deb` or `.rpm` copy says "Update with your package
  manager: download the new .deb, then, in the folder it downloaded to,
  run: `sudo apt install ./mtg-ai-set-creator-linux-x86_64.deb`" (`sudo
  dnf install ./….rpm` for the `.rpm`) with **Download .deb** instead.
  Help ▸ Check for Updates… shows the same, or "You have the newest
  version". It never downloads or installs anything by itself.
- **The offer**: a `.zip`, `.dmg` or `.tar.gz` copy (not a package's,
  whose users chose it, and not a dev build) asks once a launch, after
  the first check: "This copy doesn't update itself" / "Install Card Set
  Creator so it keeps itself up to date? Install downloads the installer
  in your browser; open it to install. This copy stays where it is."
  with **Install** (opens the installer's download), **Not Now** and
  **Don't Ask Again**, which sets Settings ▸ Updates ▸ Offer the
  installer off (`[updates] offer_installer = false`). Nothing is moved or
  deleted.
- **Where it is decided**: `updates::mode` (`feed::mode`, tested in
  `feed::tests::only_an_installed_copy_installs_others_notify`): a
  Velopack manifest beside the app means installed (unchanged); else an
  app in `/usr/` on Linux is a package's; else a portable copy; a dev
  build (no release tag) does nothing unless `MTG_UPDATE_FEED` asks.
- **Without the window**: `update --check` in such a copy prints
  `v0.1.6 available: https://github.com/fc-io/mtg-ai-set-creator/releases/download/v0.1.6/MtgAiSetCreator-win-stable-Setup.exe`
  ([cli.md](cli.md#update)).
- **Proven** on Windows, macOS and Linux (x86_64 and aarch64) by the
  update test's portable copy (below): v0.1.5-beta.12's `.zip`, `.dmg`
  and `.tar.gz`, with this code's app built as beta 12, on the Beta
  channel, report v0.1.6 with the platform's installer, whose URL
  downloads ([run](https://github.com/fc-io/mtg-ai-set-creator/actions/runs/49061864652)).

## The update test

`.github/workflows/update-test.yml` (by hand) proves an update between
two published releases on clean runners, with `script/update-test`:
install `<from>` with its installer (macOS `installer -pkg -target
CurrentUserHomeDirectory`, Windows `Setup.exe --silent`, Linux the
AppImage on x86_64 and aarch64), run the installed app's
`mtg-ai-set-creator update`, wait for `--version` to say `<to>`, and check
that `settings.toml` and `recent.toml` are unchanged. The runners share
addresses, which run out of GitHub's 60 API requests an hour without a
token (HTTP 403), so the app gets the workflow's (`MTG_UPDATE_TOKEN`);
users' apps make 2 or 3 requests a check. `script/update-test --system`
installs for all users (`sudo installer`), for trying the password
prompt by hand; only a `.pkg` from beta 10 or before allows that.

```bash
curl -X POST -H "Authorization: Bearer $(gh auth token)" \
  https://api.github.com/repos/fc-io/mtg-ai-set-creator/actions/workflows/update-test.yml/dispatches \
  -d '{"ref":"main","inputs":{"from":"v0.1.5-beta.9","to":"v0.1.5-beta.10"}}'
```

With `check` (`script/update-test --check`) it only looks: the installed
`<from>` must find `<to>`, or, with `<to>` the same as `<from>`, say it
is up to date with its channel's feed in the latest release (a new
stable release, before there is a newer one to update to):

```bash
curl -X POST -H "Authorization: Bearer $(gh auth token)" \
  https://api.github.com/repos/fc-io/mtg-ai-set-creator/actions/workflows/update-test.yml/dispatches \
  -d '{"ref":"main","inputs":{"from":"v0.1.6","to":"v0.1.6","check":true}}'
```

With `copy` set to `portable` it proves [a copy that doesn't update
itself](#copies-that-dont-update-themselves) instead, with
`script/portable-update-check`: it builds this checkout's app as
`<from>` (`MTG_BUILD_TAG`, as `<from>`'s own app predates the check),
puts it in `<from>`'s `.zip`, `.dmg` or `.tar.gz` copy, and `update
--check` has to name `<to>` and the platform's installer, whose URL has
to download:

```bash
curl -X POST -H "Authorization: Bearer $(gh auth token)" \
  https://api.github.com/repos/fc-io/mtg-ai-set-creator/actions/workflows/update-test.yml/dispatches \
  -d '{"ref":"main","inputs":{"from":"v0.1.5-beta.12","to":"v0.1.6","copy":"portable"}}'
```

On a Mac that has the app installed, `script/update-test --expand` unpacks
the `.pkg`'s app into a work folder instead of installing it; run it with
`HOME` pointing at an empty folder, so the settings and Velopack's cache
are the test's own:

```bash
HOME=$(mktemp -d) script/update-test --expand v0.1.5-beta.9 v0.1.5-beta.10
```

## The TLS proxy test

`.github/workflows/tls-proxy-test.yml` (by hand) builds the app on Linux,
macOS and Windows, lays out `<from>` as installed with it, and runs
`script/tls-proxy-test`: mitmproxy intercepts every request
(`HTTPS_PROXY`); without its CA in the system's store `update --check`
must fail on the certificate; with it (`update-ca-certificates`, the
System keychain, `certutil -addstore Root`) `<from>`'s own app still
fails, and the app built here finds `<to>`, downloads it through the
proxy and installs it.

```bash
curl -X POST -H "Authorization: Bearer $(gh auth token)" \
  https://api.github.com/repos/fc-io/mtg-ai-set-creator/actions/workflows/tls-proxy-test.yml/dispatches \
  -d '{"ref":"main","inputs":{"from":"v0.1.5-beta.9","to":"v0.1.5-beta.10"}}'
```

## Testing without a release

`MTG_UPDATE_FEED` points any build at a local feed folder (or a URL or a
GitHub repository) and turns updates on, so the whole loop runs on one
Mac: [Testing updates](production-builds.md#testing-updates).
`MTG_UPDATE_TOKEN` passes a GitHub token for a private repository
([cli.md](cli.md)). The packer (`vpk`) and the .NET SDK it needs are
installed in `~/.dotnet` on the build Mac (`DOTNET_ROOT=~/.dotnet`).
