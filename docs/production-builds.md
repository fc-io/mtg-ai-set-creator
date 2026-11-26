# Production builds and releases

Downloadable apps for macOS, Windows and Linux are built by
`.github/workflows/release.yml` from a version tag and published as that
tag's GitHub Release. The same scripts build them locally.

## Cutting a release

1. Bump the version in the workspace `Cargo.toml` (`[workspace.package]
   version`, which every crate, the macOS `Info.plist`, the Windows
   version info and App ▸ About MTG AI Set Creator use), run `cargo
   check` so `Cargo.lock` follows, and push it to `main`.
2. Tag that commit and push the tag:

   ```bash
   git tag v0.2.0 && git push origin v0.2.0
   gh run watch -R fc-io/mtg-ai-set-creator   # pick the Release run
   ```

The tag must match the version (`script/check-version`; `v0.2.0` or a
pre-release of it, `v0.2.0-rc.1`), or the build jobs fail before
building. The run:

1. **Platform check**: calls `ci.yml` (build, tests and clippy on Linux,
   Windows and macOS; [development.md](development.md#ci)). A tag runs it
   only this way; `ci.yml` has no tag trigger of its own.
2. **macOS (arm64)**, **Windows (x64)** and **Linux (x64)**, once the check
   passes: `script/bundle-mac --dist` (signed and notarised when the Apple
   secrets are set; [Signing](#signing)), `script/bundle-windows` and
   `script/bundle-linux` with the `dist` profile (thin LTO, stripped; in
   `Cargo.toml`).
3. **GitHub Release**: the three files and `SHA256SUMS`, titled "MTG AI
   Set Creator v0.2.0", with the install notes below (saying whether the
   `.dmg` came out notarised) and notes generated
   from the pull requests and commits since the last `v*` release (not
   the `sample-set-v*` ones or pre-releases; the first release has none). A tag with a `-` (`v0.2.0-rc.1`) makes a
   pre-release; any other becomes the repository's "latest" release
   (`script/publish-sample` never marks a sample set as latest). Running
   it again for a tag that has a release replaces its files.

By hand: Actions ▸ Release ▸ Run workflow, or

```bash
gh workflow run release.yml -R fc-io/mtg-ai-set-creator                  # dry run of main: no release
gh workflow run release.yml -R fc-io/mtg-ai-set-creator -f tag=v0.2.0    # (re)release an existing tag
```

A dry run builds everything from the branch and keeps the files only as
the run's artifacts (`gh run download <run-id>`). The whole run takes
roughly 25–35 minutes; macOS minutes cost ten times Linux's on a private
repository, so don't rerun it needlessly (`gh run rerun <id> --failed`
reruns only the failed jobs).

## The artifacts

| File | What it is |
| --- | --- |
| `mtg-ai-set-creator-<version>-macos-arm64.dmg` | `MTG AI Set Creator.app` (Apple silicon, macOS 11+), signed with the Developer ID and notarised ([Signing](#signing); ad hoc signed without the secrets), and a link to `/Applications` to drag it onto |
| `mtg-ai-set-creator-<version>-windows-x86_64.zip` | a folder with `MTG AI Set Creator.exe` (the app, the icon and version info embedded by `crates/app/build.rs`) and `mtg-ai-set-creator-cli.exe` (the same program for the subcommands); unpack it anywhere and run it ([Windows](#windows)) |
| `mtg-ai-set-creator-<version>-linux-x86_64.tar.gz` | a folder with the binary, `mtg-ai-set-creator.desktop`, the icon (512 px) and `install.sh`, which copies them to `~/.local` (no root); built on Ubuntu 22.04, so it runs on glibc 2.35 and newer |
| `mtg-ai-set-creator-macos-arm64.dmg`, `…-windows-x86_64.zip`, `…-linux-x86_64.tar.gz` | the same three under version-less names, so `releases/latest/download/<name>` (the README's download links) is always the newest release's; pre-releases and `sample-set-v*` releases are never "latest" |
| `SHA256SUMS` | `sha256sum` of all six (`sha256sum -c SHA256SUMS`, or `shasum -a 256 -c` on macOS) |

The icons come from `resources/icon/` (`AppIcon.icns`, `icon.ico`,
`icon-512.png`, all made by `script/make-icon.py`;
[development.md](development.md#the-app-bundle-and-icon)).

## Signing

The macOS app is signed with the company's Developer ID and notarised by
Apple once the secrets below are set (the repository's Settings ▸ Secrets
and variables ▸ Actions); without them the release still builds, ad hoc
signed. `script/bundle-mac` reads the same names from the environment, as
`native-forska.ai`'s does, so the secrets can be the same. With an
identity it signs the `.app` with the hardened runtime (no entitlements:
the app loads only system libraries) and a secure timestamp, and signs
the `.dmg`; with notarisation credentials too, `--dist` sends the `.dmg`
to Apple's notary service (`xcrun notarytool submit --wait`, a few
minutes) and staples the ticket to it (`xcrun stapler staple`).

| Secret | Value |
| --- | --- |
| `APPLE_SIGNING_IDENTITY` | `Developer ID Application: <Name> (<TEAMID>)`, as `security find-identity -v -p codesigning` prints it |
| `APPLE_CERTIFICATE` | the certificate and its private key exported as a `.p12`, base64 |
| `APPLE_CERTIFICATE_PASSWORD` | the `.p12`'s export password |
| `APPLE_API_KEY`, `APPLE_API_ISSUER`, `APPLE_API_KEY_P8` | notarising with an App Store Connect API key: its key ID, the issuer ID and the `.p8` file's contents (locally `APPLE_API_KEY_PATH`, the `.p8`'s path, instead of `_P8`) |
| `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` | or with an Apple ID: the Apple ID, an app-specific password and the team ID |

Setting it up, once:

1. **The certificate.** In the company's Apple Developer account, the
   Account Holder (on many teams the only one allowed) creates a
   "Developer ID Application" certificate: Xcode ▸ Settings ▸ Accounts ▸
   the team ▸ Manage Certificates… ▸ + ▸ Developer ID Application; or
   developer.apple.com ▸ Certificates ▸ + ▸ Developer ID Application,
   uploading a request made with Keychain Access ▸ Certificate Assistant ▸
   Request a Certificate From a Certificate Authority… (saved to disk),
   then opening the downloaded `.cer`. The private key stays in the
   keychain of the Mac that made it.
2. **The `.p12`.** On that Mac: Keychain Access ▸ login ▸ My Certificates,
   right-click "Developer ID Application: …" ▸ Export… as a `.p12` with a
   password. Keep it safe: anyone with it can sign as the company.
3. **The API key.** App Store Connect ▸ Users and Access ▸ Integrations ▸
   App Store Connect API ▸ Team Keys ▸ + (an Admin or the Account Holder),
   with Developer access. Download the `.p8` (it can be downloaded only
   once) and note its key ID and the issuer ID above the list.
4. **The secrets:**

   ```bash
   repo=fc-io/mtg-ai-set-creator
   gh secret set APPLE_SIGNING_IDENTITY -R $repo --body "Developer ID Application: <Name> (<TEAMID>)"
   base64 -i DeveloperID.p12 | gh secret set APPLE_CERTIFICATE -R $repo
   gh secret set APPLE_CERTIFICATE_PASSWORD -R $repo     # asks for it
   gh secret set APPLE_API_KEY -R $repo --body <key ID>
   gh secret set APPLE_API_ISSUER -R $repo --body <issuer ID>
   gh secret set APPLE_API_KEY_P8 -R $repo < AuthKey_<key ID>.p8
   ```

5. **Check it**, locally with the certificate in the login keychain:

   ```bash
   APPLE_SIGNING_IDENTITY="Developer ID Application: <Name> (<TEAMID>)" \
   APPLE_API_KEY=<key ID> APPLE_API_ISSUER=<issuer ID> APPLE_API_KEY_PATH=~/AuthKey_<key ID>.p8 \
     script/bundle-mac --dist
   xcrun stapler validate target/packages/*.dmg                 # "The validate action worked!"
   spctl -a -vvv -t exec "target/MTG AI Set Creator.app"        # "source=Notarized Developer ID"
   ```

   then in CI with a dry run of the release (`gh workflow run release.yml
   -R fc-io/mtg-ai-set-creator`).

A signed app is also the same app to the Keychain from one release to
the next (it is tied to the team, not to the build), so the installed app
asks for its saved keys once, not after every update
([settings.md](settings.md#api-keys)).

## Opening the unsigned apps

Builds made without the Apple secrets, and the Windows app, aren't signed
with a certificate, so each system warns the first time:

- **macOS** (unsigned builds): "Apple could not verify…". Right-click (or Control-click) the
  app ▸ Open ▸ Open; on macOS 15 and later, try to open it once, then
  System Settings ▸ Privacy & Security ▸ "Open Anyway". Or, in Terminal,
  `xattr -dr com.apple.quarantine "/Applications/MTG AI Set Creator.app"`.
- **Windows**: unzip, double-click `MTG AI Set Creator.exe` — that's the
  app; on SmartScreen's "Windows protected your PC", click More info ▸ Run
  anyway. The other file, `mtg-ai-set-creator-cli.exe`, is only for
  running commands from a terminal or scripts ([cli.md](cli.md)); you
  don't need it, and double-clicking it just flashes a console window.
- **Linux**: nothing; `chmod +x` is already set.

## Windows

Needs Windows 10 or 11 on x64, with Direct3D 11: GPUI draws with
DirectX 11 on the first adapter that has it, and a computer or VM without
a GPU (CI's runners included) gets Windows' software one, the Microsoft
Basic Render Driver (WARP), so it runs there too, slower. Nothing else to
install: the C runtime is linked in (`+crt-static`; `script/bundle-windows`
fails if the `.exe` imports `VCRUNTIME140.dll` or the Universal CRT's
DLLs), the shaders are compiled in, and the fonts are the app's own.
Git for Windows is needed for the set's history and GitHub sharing (the
app says how to install it when it's missing); `curl.exe` comes with
Windows 10 and later. Settings are in `%APPDATA%\mtg-ai-set-creator`, the
card image cache in `%LOCALAPPDATA%\mtg-ai-set-creator`, new sets in
`Documents\MTG Sets`, API keys in the Windows Credential Manager.

Double-click `MTG AI Set Creator.exe` — that's the app. The other file,
`mtg-ai-set-creator-cli.exe`, is only for running commands from a
terminal or scripts ([cli.md](cli.md)); you don't need it, and
double-clicking it just flashes a console window.

`MTG AI Set Creator.exe` is a GUI program (`windows_subsystem`, in
release builds), so no console window opens with it, and the tools it runs
(`git`, `curl`, `codex`, `claude`) open none either
(`card::platform::command`). A GUI program can't print to the console it
was started from, so the zip has `mtg-ai-set-creator-cli.exe` too: the
same `.exe` with its PE header's subsystem set to console, for the
subcommands ([cli.md](cli.md)). npm's `codex.cmd` and `claude.cmd` run as
`node <script>` (`find_bin::command`), since `cmd.exe` can't take the
agent's instructions on its command line.

### How Windows is tested

Nobody here has a Windows machine, so GitHub's `windows-latest` runners
(which have a desktop session, but no GPU) are the test bed, with
`script/smoke-windows`:

- **The Platform check** (`ci.yml`, `gh workflow run ci.yml -R
  fc-io/mtg-ai-set-creator -f os=windows`), after `cargo test --workspace`:
  - *in-app screenshots*: builds the app with `--features screenshot` and
    runs it on a copy of the sample set with a step script: it shows the
    welcome (at 1024×768 too), opens `card/bitterblossom.toml` (and its
    sidebar, with its shortcuts) and the set overview
    (`secondary-shift-o`, Ctrl+Shift+O), saves offscreen screenshots of
    the window (`windows-gui-1-start.png`, `-1-start-1024.png`,
    `-2-card.png`, `-2-card-sidebar.png`, `-3-overview.png`) and quits; it
    must exit with 0 within 3 minutes;
  - *the release zip*: `script/bundle-windows` exactly as the release
    runs it, then `script/smoke-windows zip`: unpacks it, and with
    `mtg-ai-set-creator-cli.exe` checks `--version`, `init` in a folder
    with spaces, `generate-art --missing --dry-run`, `render`, `print` of
    the sample's booster file to a PDF and `export-cockatrice` (each must
    exit with 0 and write a non-empty file); then starts `MTG AI Set
    Creator.exe` as a double-click would, checks after 15 s that it's
    still running and has a window, saves a screenshot of the desktop
    (`windows-live.png`) and ends it.

  The screenshots, logs and the zip are the run's `windows-smoke`
  artifact (`gh run download <run-id> -n windows-smoke`). Look at the
  PNGs: a crash fails the job, but only a look shows that it drew right.
- **The release** (`release.yml`): its Windows job smoke-tests the zip it
  publishes the same way (`script/smoke-windows zip`; the
  `windows-smoke-release` artifact), so a release can't ship a zip that
  doesn't start.

Windows minutes cost twice Linux's: run the Windows check after
Windows-specific changes, not on every push.

## Building locally

```bash
script/bundle-mac --dist      # macOS: target/packages/…-macos-arm64.dmg (without --dist: just the .app, release profile)
script/bundle-linux           # Linux, after script/install-linux-deps: target/packages/…-linux-x86_64.tar.gz
script/bundle-windows         # Windows, from Git Bash with the VS Build Tools: target/packages/…-windows-x86_64.zip
```

Each builds for the machine it runs on; cross-compiling (Windows or Linux
from a Mac) isn't set up, since GPUI needs each platform's SDK and system
libraries; CI builds each on its own runner.

## TODO

- **Windows code signing**: a code-signing certificate (or Azure Artifact
  Signing) to sign the `.exe`, which quiets SmartScreen; and perhaps an
  installer (cargo-packager's NSIS/MSI, as `native-forska.ai` builds),
  with a Start menu shortcut.
- **Windows on ARM64** (`aarch64-pc-windows-msvc`); x64 runs there
  emulated.
- **Linux**: an AppImage or `.deb` (cargo-packager makes both).
- **macOS Intel** (`x86_64`) or a universal binary, if anyone needs it.
- Updates inside the app (checking the latest release).
