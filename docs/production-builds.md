# Production builds and releases

Downloadable apps for Windows, Linux and macOS are built by
`.github/workflows/release.yml` from a version tag and published as that
tag's GitHub Release (the repository is public, so GitHub's runners are
free, macOS's included). `script/release-mac-local` can still build the
macOS files on a Mac and add them, for a signed build or when Actions is
down. The same scripts build them locally. Installing on Linux, for
users: [install-linux.md](install-linux.md).

## Cutting a release

Before a new build, [refresh and review the Constructed format data](development.md#updating-constructed-formats).
Keep a beta promotion on the beta's data, like its code.

1. Bump the version in the workspace `Cargo.toml` (`[workspace.package]
   version`, which every crate, the macOS `Info.plist`, the Windows
   version info and App ▸ About Card Set Creator (with AI integration)
   use), run `cargo check` so `Cargo.lock` follows, and push it to `main`.
2. Run `cargo test --workspace` on the Mac (the release's macOS job
   builds and smoke-tests the app but doesn't run the tests; the Platform
   check does, `gh workflow run ci.yml -f os=macos`).
3. Tag that commit and push the tag:

   ```bash
   git tag v0.2.0 && git push origin v0.2.0
   gh run watch -R fc-io/mtg-ai-set-creator   # pick the Release run
   ```

4. The run makes the release with every platform's files. Only if its
   macOS job can't (or to sign with the identity in your login keychain),
   add the macOS files from a clean checkout of the tag on a Mac:

   ```bash
   git worktree add ../release v0.2.0 && cd ../release
   script/release-mac-local v0.2.0     # --create if the release doesn't exist yet
   ```

Promoting a beta to stable = cut the next plain version (vX.Y.Z+1)
from that beta's code with `MTG_UPDATES_ENABLED=1`; don't relabel a
beta release as stable (its installers and update files stay in the
beta channel). If `main` has app changes since the beta, cut it from a
`release/vX.Y.Z` branch made from the beta's tag, with only the version
bump and README/release docs (v0.1.6 was beta 12 this way).

The tag must match the version (`script/check-version`; `v0.2.0` or a
pre-release of it, `v0.2.0-rc.1`), or the build jobs fail before
building. The run:

1. **Windows (x64)**: runs `cargo test --workspace` first (the only
   tests on a tag; Windows is where paths get backslashes), then
   `script/bundle-windows` with the `dist` profile (thin LTO, stripped; in
   `Cargo.toml`), smoke-tests the zip and packs the app with Velopack
   (`script/pack-velopack`; [Automatic updates](#automatic-updates)).
2. **Linux** (`linux.yml`), on Ubuntu 22.04 runners for x86_64 and
   aarch64: `script/bundle-linux --packages` (the `.tar.gz`, `.deb` and
   `.rpm`; it fails if the binary needs a glibc newer than 2.35) and
   `script/pack-velopack` (the AppImage), then each package installed and
   run in Debian, Ubuntu, Fedora, openSUSE and Arch containers
   ([install-linux.md](install-linux.md#how-linux-is-built-and-tested)).
3. **macOS (arm64)**: `script/bundle-mac --dist --velopack` (the `.dmg`
   and Velopack's `Setup.pkg`, feed and package; signed and notarized when
   the Apple secrets are set, [Signing](#signing), else ad hoc signed),
   and the app's subcommands smoke-tested (`script/smoke-linux cli`, which
   runs on macOS too).
4. **GitHub Release**, once all three have passed: the files, the Velopack files and `SHA256SUMS`, titled
   "Card Set Creator (with AI integration) v0.2.0", with the install notes and notes generated
   from the pull requests and commits since the last `v*` release (not
   the `sample-set-v*` ones or pre-releases; the first release has none). A tag with a `-` (`v0.2.0-rc.1`) makes a
   pre-release; any other becomes the repository's "latest" release
   (`script/publish-sample` never marks a sample set as latest). Running
   it again for a tag that has a release replaces its files.

`script/release-mac-local` builds with `script/bundle-mac --dist
--velopack` (signed and notarized when `APPLE_SIGNING_IDENTITY` and the
notarization variables are set, using the identity in the login keychain;
[Signing](#signing)), and uploads the `.dmg` (also under its version-less
name), the `osx` Velopack feed, package and `Setup.pkg`. Both it and the
release job merge their checksums into the release's `SHA256SUMS` instead
of replacing it, so either can run first, but not both at once. The
release's notes say how the macOS app is signed: signed and notarized,
signed with a Developer ID but not notarized yet, or not signed (the
release job from which secrets are set, the notary service's
credentials too; `script/release-mac-local` adds the line if it's
missing).

By hand: Actions ▸ Release ▸ Run workflow, or

```bash
gh workflow run release.yml -R fc-io/mtg-ai-set-creator                  # dry run of main: no release
gh workflow run release.yml -R fc-io/mtg-ai-set-creator -f tag=v0.2.0    # (re)release an existing tag
```

A dry run builds every platform from the branch and keeps the files only
as the run's artifacts (`gh run download <run-id>`): `windows-x64`,
`linux-x86_64`, `linux-aarch64`, `macos-arm64` and the `velopack-*` feeds
(`gh run rerun <id> --failed` reruns only the failed jobs).

## The artifacts

| File | What it is |
| --- | --- |
| `mtg-ai-set-creator-<version>-macos-arm64.dmg` | `Card Set Creator.app` (Apple silicon, macOS 11+), signed with the Developer ID and notarized ([Signing](#signing); ad hoc signed without the secrets), and a link to `/Applications` to drag it onto |
| `mtg-ai-set-creator-<version>-windows-x86_64.zip` | a folder with `MTG AI Set Creator.exe` (the app, the icon and version info embedded by `crates/app/build.rs`) and `mtg-ai-set-creator-cli.exe` (a small console program that runs it for the subcommands); unpack it anywhere and run it ([Windows](#windows)) |
| `mtg-ai-set-creator-<version>-linux-<arch>.AppImage` | the Linux app in one file (`<arch>` is `x86_64` or `aarch64`), made by Velopack: it updates itself ([Automatic updates](#automatic-updates)); the same file as the feed's package |
| `mtg-ai-set-creator-<version>-linux-<arch>.deb`, `….rpm` | packages (nfpm, `script/package-linux`): `/usr/bin/mtg-ai-set-creator`, the menu entry, the icons in the hicolor theme (16 to 512 px) and the licenses in `/usr/share/doc/mtg-ai-set-creator`; they declare the libraries the app needs (the `.rpm` by soname, for Fedora and openSUSE alike) and update through the package manager, not by themselves. Their version is the tag's (`0.2.0~rc.1` for `v0.2.0-rc.1`) |
| `mtg-ai-set-creator-<version>-linux-<arch>.tar.gz` | a folder with the binary, `mtg-ai-set-creator.desktop`, the icons and `install.sh`, which copies them to `~/.local` (no root; `--uninstall` removes them) |
| `mtg-ai-set-creator-macos-arm64.dmg`, `…-windows-x86_64.zip`, `…-linux-<arch>.AppImage`, `.deb`, `.rpm`, `.tar.gz` | the same under version-less names, so `releases/latest/download/<name>` (the README's download links) is always the newest release's; pre-releases and `sample-set-v*` releases are never "latest" |
| `MtgAiSetCreator-win-<channel>-Setup.exe` | the Windows installer (Velopack): installs for the user only (no admin rights) in `%LocalAppData%\MtgAiSetCreator`, adds a Start menu entry and an uninstaller (Settings ▸ Apps); the installed app updates itself ([Automatic updates](#automatic-updates)) |
| `MtgAiSetCreator-osx-<channel>-Setup.pkg` | the macOS installer (Velopack): the same `.app` as the `.dmg`'s, plus Velopack's updater; installs for the user only, in `~/Applications`, without a password ([Automatic updates](#automatic-updates)) |
| `MtgAiSetCreator-<version>-<os>-<channel>-full.nupkg`, `releases.<os>-<channel>.json`, `assets.<os>-<channel>.json`, `RELEASES-<os>-<channel>` | the update feed and package the installed apps download (`<os>` is `osx`, `win`, `linux` (x86_64) or `linux-arm64`, `<channel>` `stable` or `beta`) |
| `SHA256SUMS` | `sha256sum` of all of them (`sha256sum -c SHA256SUMS`, or `shasum -a 256 -c` on macOS) |

Every package carries `LICENSE`, `NOTICE` and `THIRD_PARTY_LICENSES.md`
([licenses.md](licenses.md#open-source-libraries)): in the `.app`'s
`Contents/Resources`, beside the app in the Windows and Linux folders
(so in Velopack's installed app and the AppImage too), and in
`/usr/share/doc/mtg-ai-set-creator` from the `.deb` and `.rpm`.

The icons come from `resources/icon/` (`AppIcon.icns`, `icon.ico`,
`icon-512.png`, `hicolor/<size>.png`, all made by `script/make-icon.py`;
[development.md](development.md#the-app-bundle-and-icon)).

### The app's name

People see **Card Set Creator (with AI integration)** (`crate::APP_NAME`):
the window, the menus, About, `--version`, the `.dmg`'s volume, the
Windows version info's FileDescription and ProductName and the Linux
`.desktop` entry. Where it doesn't fit, it's **Card Set Creator**: the
`.app` (`Card Set Creator.app`) and its `CFBundleName` and
`CFBundleDisplayName`, which macOS shows in the menu bar and the Dock, and
Velopack's `--packTitle` on both platforms (on Windows the installer and
the Start menu entry, where a pinned tile cuts long names short).

A dev build and a beta say so, since both can run on one computer beside
a release and share its settings and recent sets. The name follows the
channel (`crate::build_info`, from the release tag: none is a dev build,
one with a "-" a beta):

| | Release (`v0.2.0`) | Beta (`v0.2.0-rc.1`) | Dev (no tag) |
| --- | --- | --- | --- |
| Short (`BuildInfo::display_name`) | Card Set Creator | Card Set Creator (Beta) | Card Set Creator (Dev) |
| Full (`BuildInfo::full_name`) | Card Set Creator (with AI integration) | Card Set Creator (Beta, with AI integration) | Card Set Creator (Dev, with AI integration) |

- **In the app** (every platform): the window title (and so the Windows
  and Linux taskbars and the Window menu), the menus' About, Quit and
  Help items, About's heading and `--version` say the full name; the macOS
  app menu's title is the short one. The title bar, which the app draws
  itself (the window title isn't shown in the window), has the short name
  at its right in a dev build (orange) or a beta (blue); a release's has
  none. Code that names the build (a set open elsewhere, say) uses
  `build_info::current().display_name()`.
- **The macOS bundle** (`script/bundle-mac`, which reads the tag from
  `TAG` or `MTG_BUILD_TAG` as `build.rs` does, through `script/app-name`):
  `CFBundleName` is the short name, so the menu bar says "Card Set
  Creator (Beta)" in a beta. A dev build's `.app` is `target/Card Set
  Creator (Dev).app`, with a DEV band on its icon
  (`resources/icon/AppIcon-dev.icns`, `script/make-icon.py --dev`; the
  app sets its Dock icon itself only when it isn't in a bundle,
  `src/app_icon.rs`), so the Finder, the Dock and Spotlight tell it from
  an installed release. A release's `.app`, beta or stable, stays `Card
  Set Creator.app`: Velopack's installer names the `.app` it installs
  after `--packTitle`, not the bundle it was given, and an update swaps
  the bundle in place under the name it was installed with
  ([auto-updates.md](auto-updates.md#unsigned-what-users-see)). A beta
  named "Card Set Creator (Beta).app" would be a second install beside
  the existing ones (the same package ID and bundle ID), and a beta user
  who moves to the stable channel would keep "(Beta)" in the name of a
  stable app; so `--packTitle` and the `.dmg`'s `.app` keep the release's
  name. A beta shows as "Card Set Creator (Beta)" in the Finder and the
  Dock all the same, through a localized display name:
  `LSHasLocalizedDisplayName` and `CFBundleDisplayName` in
  `Contents/Resources/en.lproj/InfoPlist.strings`, which macOS shows
  only while the plain `CFBundleDisplayName` is the `.app`'s name ("Card
  Set Creator"), so a user's own name for it still wins. An update to a
  release replaces the bundle, and with it the "(Beta)".
- **Windows**: the `.exe`'s FileDescription (Task Manager) is the full
  name with "Beta" or "Dev" (`crates/app/build.rs`); ProductName stays
  the release's. The installer and the Start menu entry keep "Card Set
  Creator" (`--packTitle`), as on macOS.
- **Linux**: the `.desktop` entry's `Name` is the full name with "Beta"
  or "Dev" (`script/bundle-linux`); its file, icon and window class stay,
  so an update or a reinstall replaces the same entry.

Internal names keep `mtg-ai-set-creator` / `MtgAiSetCreator`, so
installs, updates and data stay put: the Velopack package ID
`MtgAiSetCreator` and its channels, the bundle ID
`com.fc-io.mtg-ai-set-creator` (a dev build's too, so it shares the
Keychain entries and settings), the settings and cache folders
(`mtg-ai-set-creator`) with `settings.toml` and `recent.toml`, the
Keychain and Credential Manager entries, `Documents/MTG Sets`, a set's
`.mtg/` and its formats, the binary, crate and release file names
(`mtg-ai-set-creator-…`), the repository, and `MTG AI Set Creator.exe`
(Velopack's main exe, which `mtg-ai-set-creator-cli.exe` starts too). A
set's history commits as "MTG AI Set Creator"
(`card::history::DEFAULT_NAME`), and the app recognizes GitHub sets
shared under either description (`sync::github::SET_DESCRIPTION`).
Files and data the app writes (a set's `README.md` and `.gitignore`, a
PDF's creator, `settings.toml`'s header) name the app without a channel.

## Signing

The macOS app is signed with the company's Developer ID and notarized by
Apple once the secrets below are set (the repository's Settings ▸ Secrets
and variables ▸ Actions); without them the release still builds, ad hoc
signed. `script/bundle-mac` reads the same names from the environment, as
`native-forska.ai`'s does, so the secrets can be the same. With an
identity it signs the `.app` with the hardened runtime (no entitlements:
the app loads only system libraries) and a secure timestamp, and signs
the `.dmg`; with notarization credentials too, `--dist` sends the `.dmg`
to Apple's notary service (`xcrun notarytool submit --wait`, a few
minutes) and staples the ticket to it (`xcrun stapler staple`).

The certificate alone (`APPLE_SIGNING_IDENTITY`, `APPLE_CERTIFICATE`,
`APPLE_CERTIFICATE_PASSWORD`) is enough to sign: the app, in the `.dmg`,
the `Setup.pkg` and the update package, and the `.dmg` are then signed
with the Developer ID but not notarized, so Gatekeeper still asks on a
download, and the `.pkg` itself stays unsigned without
`APPLE_INSTALLER_IDENTITY`. vpk signs the app again after adding its
updater, with `resources/macos/app.entitlements` (none), not its own
default, which is for .NET apps (JIT, unsigned memory, library
validation off).

| Secret | Value |
| --- | --- |
| `APPLE_SIGNING_IDENTITY` | `Developer ID Application: <Name> (<TEAMID>)`, as `security find-identity -v -p codesigning` prints it |
| `APPLE_INSTALLER_IDENTITY` | `Developer ID Installer: <Name> (<TEAMID>)`: signs the Velopack `.pkg` with `productsign`, after `script/pack-velopack` makes it "for me only" (its certificate in the same `.p12`) |
| `APPLE_CERTIFICATE` | the certificate and its private key exported as a `.p12`, base64 |
| `APPLE_CERTIFICATE_PASSWORD` | the `.p12`'s export password |
| `APPLE_INSTALLER_CERTIFICATE`, `APPLE_INSTALLER_CERTIFICATE_PASSWORD` | the installer certificate as a `.p12` of its own (base64) and its password, when it isn't in `APPLE_CERTIFICATE`'s |
| `APPLE_API_KEY`, `APPLE_API_ISSUER`, `APPLE_API_KEY_P8` | notarizing with an App Store Connect API key: its key ID, the issuer ID and the `.p8` file's contents (locally `APPLE_API_KEY_PATH`, the `.p8`'s path, instead of `_P8`) |
| `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` | or with an Apple ID: the Apple ID, an app-specific password and the team ID |

Setting it up, once: [Signing setup (macOS)](#signing-setup-macos). To
check it locally, with the certificate in the login keychain:

```bash
APPLE_SIGNING_IDENTITY="Developer ID Application: <Name> (<TEAMID>)" \
APPLE_API_KEY=<key ID> APPLE_API_ISSUER=<issuer ID> APPLE_API_KEY_PATH=~/AuthKey_<key ID>.p8 \
  script/bundle-mac --dist
xcrun stapler validate target/packages/*.dmg                 # "The validate action worked!"
spctl -a -vvv -t exec "target/Card Set Creator (Dev).app"    # "source=Notarized Developer ID"
```

`script/release-mac-local` signs the same way with those variables set.

A signed app is also the same app to the Keychain from one release to
the next (it is tied to the team, not to the build), so the installed app
asks for its saved keys once, not after every update
([settings.md](settings.md#api-keys)).

## Signing setup (macOS)

A checklist for signing and notarizing the macOS app, the `.dmg` and the
Velopack `.pkg`. Until it's done, the release builds unsigned (ad hoc
signed) apps.

1. **Join the Apple Developer Program** (developer.apple.com/programs,
   99 USD a year), as an organization (needs a D-U-N-S number) or as an
   individual. Note the **team ID** (Membership details).
2. **Two certificates**, made by the Account Holder: Xcode ▸ Settings ▸
   Accounts ▸ the team ▸ Manage Certificates… ▸ + ▸ **Developer ID
   Application** (signs the app and the `.dmg`), and again ▸ **Developer
   ID Installer** (signs the `.pkg`). Or on developer.apple.com ▸
   Certificates ▸ +, uploading a request from Keychain Access ▸
   Certificate Assistant ▸ Request a Certificate From a Certificate
   Authority… (saved to disk), then opening each downloaded `.cer`.
3. **One `.p12` with both**: Keychain Access ▸ login ▸ My Certificates,
   select "Developer ID Application: …" and "Developer ID Installer: …"
   (with their keys) ▸ right-click ▸ Export 2 items… as a `.p12` with a
   password. Keep it safe: it signs as you. Export one certificate of
   each kind only: with two of the same name in the `.p12`, signing by
   name is ambiguous and `codesign` refuses. The two can also be a
   `.p12` each: the installer's then goes in
   `APPLE_INSTALLER_CERTIFICATE` (and its password in
   `APPLE_INSTALLER_CERTIFICATE_PASSWORD`).
4. **An App Store Connect API key** for notarizing: App Store Connect ▸
   Users and Access ▸ Integrations ▸ App Store Connect API ▸ Team Keys ▸
   + (Admin or Account Holder), access "Developer". Download the `.p8`
   (only once) and note its **key ID** and the **issuer ID** above the list.
5. **The repository secrets** (Settings ▸ Secrets and variables ▸
   Actions, or `gh`):

   ```bash
   repo=fc-io/mtg-ai-set-creator
   gh secret set APPLE_SIGNING_IDENTITY -R $repo --body "Developer ID Application: <Name> (<TEAMID>)"
   gh secret set APPLE_INSTALLER_IDENTITY -R $repo --body "Developer ID Installer: <Name> (<TEAMID>)"
   base64 -i DeveloperID.p12 | gh secret set APPLE_CERTIFICATE -R $repo
   gh secret set APPLE_CERTIFICATE_PASSWORD -R $repo     # asks for it
   gh secret set APPLE_API_KEY -R $repo --body <key ID>
   gh secret set APPLE_API_ISSUER -R $repo --body <issuer ID>
   gh secret set APPLE_API_KEY_P8 -R $repo < AuthKey_<key ID>.p8
   ```

   The identities are written exactly as `security find-identity -v`
   prints them. Instead of the API key, `APPLE_ID`, `APPLE_PASSWORD` (an
   app-specific password) and `APPLE_TEAM_ID` work too.
6. **Check it** locally, with the certificates in the login keychain:
   [Signing](#signing) shows how to check the `.dmg`, and
   `script/bundle-mac --dist --velopack` with the variables set logs vpk
   signing and notarizing the app, then `productsign`, `notarytool` and
   `stapler` on the `.pkg` (`script/pack-velopack` changes the `.pkg`
   after vpk, which would break vpk's signature, so it signs it itself);
   `spctl --assess --type install` ends with "accepted". All of it runs
   in `release.yml` with the repository's secrets since v0.1.5-beta.12:
   its `.dmg`, the app in it and the `Setup.pkg` are signed, notarized
   and stapled (`spctl`: "accepted, source=Notarized Developer ID";
   `pkgutil --check-signature`: "trusted by the Apple notary service"),
   the app with no entitlements. The macOS release files
   are built by `release.yml`'s macOS job, which signs with the
   repository secrets (`script/release-mac-local` uses the login
   keychain instead).

## Signing setup (Windows)

A checklist for signing `Setup.exe` and the app's `.exe` in the Velopack
package (vpk signs both; the `.zip` stays unsigned). Until it's done,
they are unsigned and SmartScreen warns. Pick one way:

**A. Azure Artifact Signing** (formerly Trusted Signing; recommended:
about 10 USD a month, no hardware, instant SmartScreen reputation):

1. **An Azure account with a subscription** (azure.microsoft.com, pay as
   you go).
2. **Register the resource provider** `Microsoft.CodeSigning` (portal ▸
   Subscriptions ▸ the subscription ▸ Resource providers).
3. **Create an Artifact Signing account** (portal ▸ Create a resource ▸
   "Artifact Signing"/"Trusted Signing" account, Basic tier). Note its
   **name** and its region's **endpoint** (e.g.
   `https://weu.codesigning.azure.net/`).
4. **Identity validation** (the account ▸ Identity validations ▸ New):
   as an organization (registered at least 3 years ago in the US,
   Canada, the EU or the UK) or as an individual developer. Microsoft
   checks the documents; it can take days.
5. **A certificate profile** (the account ▸ Certificate profiles ▸
   Create ▸ **Public Trust**) on the validated identity. Note its **name**.
6. **A service principal for CI**: portal ▸ Microsoft Entra ID ▸ App
   registrations ▸ New registration ("mtg-ai-set-creator-signing") ▸
   Certificates & secrets ▸ New client secret. Note the **tenant ID**,
   **client ID** and the secret's **value**. Then on the signing account
   ▸ Access control (IAM) ▸ Add role assignment ▸ **Artifact Signing
   Certificate Profile Signer** (formerly Trusted Signing Certificate
   Profile Signer) ▸ that app.
7. **The repository secrets**:

   ```bash
   repo=fc-io/mtg-ai-set-creator
   gh secret set AZURE_TRUSTED_SIGNING_ENDPOINT -R $repo --body https://weu.codesigning.azure.net/
   gh secret set AZURE_TRUSTED_SIGNING_ACCOUNT -R $repo --body <account name>
   gh secret set AZURE_TRUSTED_SIGNING_PROFILE -R $repo --body <certificate profile name>
   gh secret set AZURE_TENANT_ID -R $repo --body <tenant ID>
   gh secret set AZURE_CLIENT_ID -R $repo --body <client ID>
   gh secret set AZURE_CLIENT_SECRET -R $repo        # asks for the secret's value
   ```

   The release writes the first three into vpk's `--azureTrustedSignFile`
   JSON; vpk logs in with the other three (Azure's
   `DefaultAzureCredential` reads them from the environment).

**B. An OV or EV code-signing certificate** from a CA (Certum, SSL.com,
DigiCert, Sectigo, …; an OV certificate builds SmartScreen reputation
over time, an EV one has it at once). Since 2023 their keys live on a
hardware token or in the CA's cloud HSM, so most can't simply be
exported; one that comes as a `.pfx` can be used here:

```bash
base64 -i codesign.pfx | gh secret set WINDOWS_CERTIFICATE -R fc-io/mtg-ai-set-creator
gh secret set WINDOWS_CERTIFICATE_PASSWORD -R fc-io/mtg-ai-set-creator
```

vpk then signs with `signtool` (`/fd sha256 /tr http://timestamp.digicert.com`).
A cloud-HSM certificate needs the CA's own signing tool, through vpk's
`--signTemplate` in `script/pack-velopack`.

**Check it** with a dry run of the release: the Windows job's "Pack with
Velopack" step logs each file signed; on Windows, right-click
`Setup.exe` ▸ Properties ▸ Digital Signatures.

Signing with Azure Artifact Signing hasn't been tried here yet (no
account); vpk 1.2 signs through `signtool.exe` and Microsoft's signing
library, vpk 1.3 directly.

## Automatic updates

Status, what's left and the rollout checklist: [auto-updates.md](auto-updates.md).

The app updates itself with [Velopack](https://docs.velopack.io): the
`velopack` crate in the app (`crates/app/src/updates/`) and its `vpk`
packer in the release (`script/pack-velopack`).

- **Packing.** The release's macOS, Windows and Linux jobs run `vpk pack`
  on the app they built: the update package (`…-full.nupkg`, the whole app;
  no delta packages yet), the feed that lists it (`releases.<channel>.json`)
  and the installers (`Setup.exe`, `Setup.pkg`; on Linux the AppImage,
  which is the app itself), uploaded to the GitHub release with the rest.
  On macOS `script/pack-velopack` then makes the `.pkg` install for the
  user only (`~/Applications`, no password for installing or updating):
  vpk's Distribution offers "for all users" too and has no option against
  it, so the script expands the `.pkg` (`pkgutil --expand`), sets
  `<domains enable_anywhere="false" enable_currentUserHome="true"
  enable_localSystem="false"/>`, flattens it again (`pkgutil --flatten`)
  and checks `installer -pkg … -dominfo` says only
  `CurrentUserHomeDirectory`; signing comes after (`productsign`,
  [Signing](#signing)). The checksums in `SHA256SUMS` are made from these
  final files. `script/check-pkg` installs it on the release's macOS
  runner to prove it.
  The `.zip`, `.dmg` and `.tar.gz` stay for manual installs, and the `.deb`
  and `.rpm` for package managers; those copies don't update themselves
  (a `.deb` or `.rpm` install says "updates via your package manager",
  `Off::PackageManager` in `crates/app/src/updates/feed.rs`, from the app
  being in `/usr`).
- **Channels** come from the tag, with the OS in the name, since one
  release holds every platform's feed: `osx-stable`, `win-stable`,
  `linux-stable` and `linux-arm64-stable` for `v0.2.0`, `osx-beta`,
  `win-beta`, `linux-beta` and `linux-arm64-beta` for `v0.2.0-rc.1`
  (`feed::platform` adds the architecture on Linux, where both are
  released). The Velopack
  version is the tag's (`0.2.0-rc.1`), so a beta is older than its
  stable release. Settings ▸ Updates ▸ Channel: Stable looks in the
  stable channel of the latest non-pre-releases; Beta in both, taking
  the newer. A pre-release that is later marked as the latest release on
  GitHub stays in the beta channel: release a stable version with its
  own tag (`v0.2.0`) to reach stable users.
- **In the app**: Velopack's startup hook runs first in `main`. An app
  installed by the installer looks at launch and every 6 hours; with
  "Install updates automatically" on (the default) it downloads the
  update in the background, and when the app quits (after the tabs are
  written, as always) Velopack's updater replaces it. It never restarts
  by itself; the status bar's "Update ready: vX · installs on restart"
  offers a restart into it, reopening the same set. With it off, the
  status bar says "Update available" and a click downloads it. Help ▸
  Check for Updates… looks now. An app not installed by Velopack
  (`cargo run`, the zip, the `.dmg`, a dev build) skips all of this; its
  About says "not installed by the installer: updates off".
- **The feed** is the GitHub releases of Settings ▸ Updates ▸ Releases
  from (`https://github.com/fc-io/mtg-ai-set-creator`). The app reads
  them through GitHub's API without a token (60 requests an hour per
  address; each check makes one or two); `MTG_UPDATE_TOKEN` passes one,
  for a private repository.
- **HTTPS**: the app fetches the feed and the packages itself
  (`updates/source.rs`, Velopack's GitHub and web sources done again)
  with `ureq` and `rustls-platform-verifier`, so it trusts the system's
  certificates and works behind TLS-inspecting proxies; Velopack's own
  requests trust only its built-in roots. `SSL_CERT_FILE` and
  `SSL_CERT_DIR` replace the system's
  ([auto-updates.md](auto-updates.md#networks-that-inspect-https)).

### Turning updates on

The switch is the repository variable `MTG_UPDATES_ENABLED`, which the
release workflow (and `script/release-mac-local`) passes to the build:
`beta` turns updates on in pre-releases only, `1` in every release,
anything else (or unset) off. It was `beta` from v0.1.5-beta.9 (on for
Beta only) and is `1` since v0.1.6 (Stable too;
[auto-updates.md](auto-updates.md)). A build without
them says "off in this build" in About and Settings ▸ Updates.

```bash
curl -X PATCH -H "Authorization: Bearer $(gh auth token)" \
  https://api.github.com/repos/fc-io/mtg-ai-set-creator/actions/variables/MTG_UPDATES_ENABLED \
  -d '{"name":"MTG_UPDATES_ENABLED","value":"1"}'   # Stable too
```

The first release built with them on has to be installed by hand once
(with `Setup.exe`, the `.pkg` or the AppImage); from then on it updates
itself. Locally, `MTG_UPDATES_ENABLED=1 cargo build` builds the same way.

### Testing updates

`MTG_UPDATE_FEED` turns updates on in any build and points them at a
feed folder (or a URL, or a GitHub repository's address), so the whole
loop can be run on one Mac without a release:

```bash
feed=/tmp/mtg-feed; mkdir -p $feed
script/bundle-mac                                      # version A
MTG_PACK_ID=MtgAiSetCreatorTest MTG_PACK_OUT=$feed script/pack-velopack "target/Card Set Creator (Dev).app"
mkdir -p /tmp/mtg-a && ditto -x -k $feed/MtgAiSetCreatorTest-osx-stable-Portable.zip /tmp/mtg-a
# bump the version in Cargo.toml (don't commit it), cargo check, then version B:
script/bundle-mac
MTG_PACK_ID=MtgAiSetCreatorTest MTG_PACK_OUT=$feed MTG_PACK_VERSION=0.1.5-test.1 script/pack-velopack "target/Card Set Creator (Dev).app"
MTG_UPDATE_FEED=$feed MTG_SETTINGS_FILE=/tmp/mtg-a/settings.toml MTG_RECENT_FILE=/tmp/mtg-a/recent.toml \
  "/tmp/mtg-a/Card Set Creator.app/Contents/MacOS/mtg-ai-set-creator"
```

A finds B, downloads it (to `~/Library/Caches/velopack/MtgAiSetCreatorTest`)
and shows "Update ready"; quit it, and `/tmp/mtg-a` holds B. The test
package ID keeps it apart from a real install, and the portable copy
runs where it's unpacked, so nothing in `/Applications` changes.

## Opening the unsigned apps

Builds made without the Apple secrets, and the Windows app, aren't signed
with a certificate, so each system warns the first time:

- **macOS** (unsigned builds): "Apple could not verify…". Right-click (or Control-click) the
  app ▸ Open ▸ Open; on macOS 15 and later, try to open it once, then
  System Settings ▸ Privacy & Security ▸ "Open Anyway". Or, in Terminal,
  `xattr -dr com.apple.quarantine "/Applications/Card Set Creator.app"`.
- **Windows**: unzip, double-click `MTG AI Set Creator.exe` — that's the
  app; on SmartScreen's "Windows protected your PC", click More info ▸ Run
  anyway. The other file, `mtg-ai-set-creator-cli.exe`, is only for
  running commands from a terminal or scripts ([cli.md](cli.md)); you
  don't need it, and double-clicking it just flashes a console window.
- **Linux**: nothing to approve; the AppImage needs `chmod +x` after
  downloading (browsers drop the executable bit) and FUSE's
  `fusermount` (the static runtime needs no `libfuse2`;
  [install-linux.md](install-linux.md#appimage)).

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
was started from, and a terminal doesn't wait for it, so the zip has
`mtg-ai-set-creator-cli.exe` too, for the subcommands ([cli.md](cli.md)):
a console program of a few hundred KB (`crates/cli_launcher`) that starts
`MTG AI Set Creator.exe` beside it with the same arguments and its own
standard handles, waits for it (ignoring Ctrl+C, which stops the app) and
exits with its exit code. A subcommand attaches to the console of the
program that started it (`AttachConsole`, keeping the handles it was given,
so redirecting to a file or pipe works; `crates/app/src/console.rs`). So
the app is in the zip, the installer and the package once. npm's `codex.cmd` and `claude.cmd` run as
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
    (`secondary-shift-o`, Ctrl+Shift+O), the in-window menu bar (File,
    GitHub and, at 760 points wide, the ☰ fold) and Play Mode in its own
    window (its Home, then a game against the Non-LLM bot after a first
    turn), saves offscreen screenshots of each (`windows-gui-1-start.png`,
    `-1-start-1024.png`, `-2-card.png`, `-2-card-sidebar.png`,
    `-3-overview.png`, `-4-menu-file.png`, `-5-menu-github.png`,
    `-6-narrow.png`, `-6-menu-narrow.png`, `-7-play-home.png`,
    `-8-play-game.png`) and quits; it must exit with 0 within 3 minutes;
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
- **The release** (`release.yml`): its Windows job runs `cargo test
  --workspace`, and smoke-tests the zip it
  publishes the same way (`script/smoke-windows zip`; the
  `windows-smoke-release` artifact), so a release can't ship a zip that
  doesn't start.

Run the Windows check after Windows-specific changes, not on every push
(the minutes are free on a public repository, but a run takes a while).

## Building locally

```bash
script/bundle-mac --dist      # macOS: target/packages/…-macos-arm64.dmg (without --dist: just the .app, release profile)
script/release-mac-local v0.2.0   # macOS: build it and add it to the tag's release (Cutting a release)
script/bundle-linux           # Linux, after script/install-linux-deps: target/packages/…-linux-<arch>.tar.gz
script/bundle-linux --packages   # and the .deb and .rpm (needs nfpm); then the AppImage:
script/pack-velopack target/packager/mtg-ai-set-creator-<version>-linux-<arch>   # (needs vpk and squashfs-tools)
script/bundle-windows         # Windows, from Git Bash with the VS Build Tools: target/packages/…-windows-x86_64.zip
```

Each builds for the machine it runs on; CI builds each platform on its
own runners. Windows can be cross-built from a Mac in a pinch (as
v0.1.5-beta.5 was, with Actions unavailable): `cargo install cargo-xwin`,
Homebrew's LLVM (`clang-cl`, `llvm-rc`; `crates/app/build.rs` embeds the
icon and version info with it) on the `PATH`, then `TAG=<tag>
RUSTFLAGS="-C target-feature=+crt-static" cargo xwin build --profile dist
--locked -p app -p cli_launcher --target x86_64-pc-windows-msvc`. One catch: GPUI's
build script compiles its DirectX shaders with `fxc.exe` only on a
Windows host, so the build stops at `gpui-pre-windows` missing
`shaders_bytes.rs` in its `OUT_DIR`. The shaders don't change while
`Cargo.lock` doesn't: that file can be made from the DXBC blobs in an
earlier Windows release of the same lock (as `const <MODULE>_VERTEX_BYTES:
&[u8] = &[…];` lines, `<MODULE>_FRAGMENT_BYTES` too, for each module in
GPUI's `build.rs`). Package it as `script/bundle-windows` does and pack it with `vpk '[win]' pack`
(the arguments of `script/pack-velopack`'s Windows branch). It hasn't run
the Windows tests or smoke test, so prefer the release workflow.

## TODO

- **Signing**: Windows, its certificate and secrets
  ([Windows](#signing-setup-windows); macOS is done, since
  v0.1.5-beta.12); the Windows `.zip`'s `.exe` stays
  unsigned even then (only the Velopack package is signed).
- **Updates**: delta packages (`vpk download` of the previous release
  before packing); the `.dmg`'s app updating itself too (the Velopack
  portable `.app` in the `.dmg`).
- **Windows on ARM64** (`aarch64-pc-windows-msvc`); x64 runs there
  emulated.
- **Linux**: an apt/dnf repository (so the system updates the `.deb` and
  `.rpm` by itself) and signed packages; Flatpak (its sandbox is in the
  way of running the `codex`, `claude` and `git` the user installed;
  [install-linux.md](install-linux.md#not-yet)).
- **macOS Intel** (`x86_64`) or a universal binary, if anyone needs it.
