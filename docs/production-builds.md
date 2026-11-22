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
   passes: `script/bundle-mac --dist`, `script/bundle-windows` and
   `script/bundle-linux` with the `dist` profile (thin LTO, stripped; in
   `Cargo.toml`).
3. **GitHub Release**: the three files and `SHA256SUMS`, titled "MTG AI
   Set Creator v0.2.0", with the install notes below and notes generated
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
| `mtg-ai-set-creator-<version>-macos-arm64.dmg` | `MTG AI Set Creator.app` (Apple silicon, macOS 11+), ad hoc signed, and a link to `/Applications` to drag it onto |
| `mtg-ai-set-creator-<version>-windows-x86_64.zip` | a folder with `MTG AI Set Creator.exe`, the icon and version info embedded (`crates/app/build.rs`); unpack it anywhere and run it |
| `mtg-ai-set-creator-<version>-linux-x86_64.tar.gz` | a folder with the binary, `mtg-ai-set-creator.desktop`, the icon (512 px) and `install.sh`, which copies them to `~/.local` (no root); built on Ubuntu 22.04, so it runs on glibc 2.35 and newer |
| `SHA256SUMS` | `sha256sum` of the three (`sha256sum -c SHA256SUMS`, or `shasum -a 256 -c` on macOS) |

The icons come from `resources/icon/` (`AppIcon.icns`, `icon.ico`,
`icon-512.png`, all made by `script/make-icon.py`;
[development.md](development.md#the-app-bundle-and-icon)).

## Opening the unsigned apps

The apps aren't signed with a certificate yet, so each system warns the
first time:

- **macOS**: "Apple could not verify…". Right-click (or Control-click) the
  app ▸ Open ▸ Open; on macOS 15 and later, try to open it once, then
  System Settings ▸ Privacy & Security ▸ "Open Anyway". Or, in Terminal,
  `xattr -dr com.apple.quarantine "/Applications/MTG AI Set Creator.app"`.
- **Windows**: SmartScreen's "Windows protected your PC": More info ▸ Run
  anyway.
- **Linux**: nothing; `chmod +x` is already set.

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

- **macOS signing and notarisation**: needs an Apple Developer account
  (Developer ID Application certificate, an App Store Connect API key).
  Then `codesign --options runtime --timestamp` with the identity in
  `script/bundle-mac`, `xcrun notarytool submit --wait` and `xcrun stapler
  staple` on the `.dmg`, with the secrets in the repository's Actions
  secrets, as `native-forska.ai`'s `release.yml` does.
- **Windows code signing**: a code-signing certificate (or Azure Artifact
  Signing) to sign the `.exe`, which quiets SmartScreen; and perhaps an
  installer (cargo-packager's NSIS/MSI, as `native-forska.ai` builds).
- **Linux**: an AppImage or `.deb` (cargo-packager makes both).
- **macOS Intel** (`x86_64`) or a universal binary, if anyone needs it.
- Updates inside the app (checking the latest release).
