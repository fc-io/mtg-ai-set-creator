# Install on Linux

Card Set Creator (with AI integration) runs on 64-bit Linux, on Intel/AMD
(`x86_64`) and ARM (`aarch64`) computers, with glibc 2.35 or newer: Ubuntu
22.04 and later, Debian 12 and later, Linux Mint 21 and later, Fedora,
openSUSE Tumbleweed, Arch and others as new. The downloads are on each
[release](https://github.com/fc-io/mtg-ai-set-creator/releases); the
links below always fetch the newest stable one. Most people want the
AppImage: it updates itself.

## Which download?

| You have | Download | Updates |
| --- | --- | --- |
| Most distros: just download and run | the **AppImage** | the app updates itself |
| Ubuntu, Debian, Linux Mint, Pop!_OS | the **`.deb`** | with your system's updates, when you install a newer `.deb` |
| Fedora, openSUSE | the **`.rpm`** | the same, with a newer `.rpm` |
| Anything else, or you'd rather copy files yourself | the **`.tar.gz`** | download a newer one |

Not sure which processor you have? Run `uname -m`: `x86_64` or
`aarch64`.

| | x86_64 (Intel/AMD) | aarch64 (ARM) |
| --- | --- | --- |
| AppImage | [download](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-x86_64.AppImage) | [download](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-aarch64.AppImage) |
| `.deb` | [download](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-x86_64.deb) | [download](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-aarch64.deb) |
| `.rpm` | [download](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-x86_64.rpm) | [download](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-aarch64.rpm) |
| `.tar.gz` | [download](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-x86_64.tar.gz) | [download](https://github.com/fc-io/mtg-ai-set-creator/releases/latest/download/mtg-ai-set-creator-linux-aarch64.tar.gz) |

The beta's files are on its release page (the README's Download section
links it). Checksums are in each release's `SHA256SUMS`:
`sha256sum -c --ignore-missing SHA256SUMS` in the folder you downloaded
to.

## Git

The app runs `git` for a set's history and for sharing on GitHub, so it
must be installed, whichever download you pick (you never have to use it
yourself). Many distros have it already; `git --version` tells.

| Download | Git |
| --- | --- |
| AppImage, `.tar.gz` | install it yourself, as below |
| `.deb`, `.rpm` | comes with the package, unless your system skips recommended packages |
| NixOS | not in `appimage-run`: add `git` ([NixOS](#nixos)) |

```bash
sudo apt install git        # Debian, Ubuntu, Linux Mint
sudo dnf install git        # Fedora
sudo zypper install git     # openSUSE
sudo pacman -S git          # Arch
```

Sharing needs Git 2.38 or newer, and opening sets from GitHub works best
with 2.45. Ubuntu 22.04 and Linux Mint 21 have 2.34, too old to merge
other people's changes; get a newer one from Git's own PPA:

```bash
sudo add-apt-repository ppa:git-core/ppa && sudo apt update && sudo apt install git
```

The app says so when Git is missing or too old, with your distro's command
to copy, and goes on by itself once it is there: no restart needed.

## AppImage

One file that is the whole app. Make it executable and run it:

```bash
cd ~/Downloads
chmod +x mtg-ai-set-creator-linux-x86_64.AppImage
./mtg-ai-set-creator-linux-x86_64.AppImage
```

Or right-click it in your file manager ▸ Properties ▸ Permissions ▸ "Allow
executing file as program", then double-click it. Keep it somewhere it
can stay, such as `~/Applications`: it updates itself in place.

It mounts itself with FUSE. Its runtime is the static one (AppImage's
type2-runtime), so it needs only the `fusermount` program, not the
`libfuse2` library older AppImages want: Ubuntu 24.04, Fedora and most
desktops have it (`fuse3`). If it says it can't mount, install it:

```bash
sudo apt install fuse3      # Debian, Ubuntu (libfuse2t64 isn't needed)
sudo dnf install fuse3      # Fedora
sudo pacman -S fuse3        # Arch
```

Without FUSE (some containers and locked-down machines), run it with
`--appimage-extract-and-run`, or unpack it once and run what's inside:

```bash
./mtg-ai-set-creator-linux-x86_64.AppImage --appimage-extract-and-run
./mtg-ai-set-creator-linux-x86_64.AppImage --appimage-extract   # makes squashfs-root/
squashfs-root/AppRun
```

The AppImage doesn't add a menu entry by itself; a tool such as Gear
Lever or AppImageLauncher does, or use the `.deb`/`.rpm`/`.tar.gz`. It
doesn't contain [Git](#git): install that too.

## .deb (Ubuntu, Debian, Linux Mint)

```bash
sudo apt install ./mtg-ai-set-creator-linux-x86_64.deb
```

(the `./` matters: it tells apt it's a file). apt installs what the app
needs with it (the Vulkan loader, xkbcommon, xcb, Wayland's client
library, D-Bus) and, by default, Mesa's Vulkan drivers, git and curl.

## .rpm (Fedora, openSUSE)

```bash
sudo dnf install ./mtg-ai-set-creator-linux-x86_64.rpm                         # Fedora
sudo zypper install --allow-unsigned-rpm ./mtg-ai-set-creator-linux-x86_64.rpm  # openSUSE
```

The package isn't signed with a GPG key yet, hence zypper's option; dnf
installs a local file without asking.

## .tar.gz

A folder with the app, its menu entry and icons, and `install.sh`, which
copies them to `~/.local` for your user (no root):

```bash
tar xzf mtg-ai-set-creator-linux-x86_64.tar.gz
cd mtg-ai-set-creator-*-linux-x86_64 && ./install.sh
```

It needs the same libraries as the `.deb`
([Troubleshooting](#it-doesnt-start)) and [Git](#git).

## Running it

Find **Card Set Creator (with AI integration)** in your app menu (the
`.deb`, `.rpm` and `.tar.gz` add it), or run `mtg-ai-set-creator` in a
terminal. The same command is the app's command line, for scripts:
`mtg-ai-set-creator --version`, `mtg-ai-set-creator render <set>` and
the rest in [cli.md](cli.md) (with the AppImage, give those to the
AppImage: `./…AppImage render <set>`). The first launch shows "Get
started", to connect an AI agent and GitHub.

## Where things are

| What | Where |
| --- | --- |
| Settings (`settings.toml`) | `~/.config/mtg-ai-set-creator/` (`$XDG_CONFIG_HOME`) |
| Recently opened sets (`recent.toml`) | `~/.local/share/mtg-ai-set-creator/` (`$XDG_DATA_HOME`) |
| Card image cache | `~/.cache/mtg-ai-set-creator/` (`$XDG_CACHE_HOME`; safe to delete) |
| New sets | `~/Documents/MTG Sets` (your Documents folder, `xdg-user-dir DOCUMENTS`) |
| API keys and the GitHub sign-in | your keyring, through the Secret Service ([Keys and the keyring](#keys-and-the-keyring)) |
| The app | AppImage: where you put it; `.deb`/`.rpm`: `/usr/bin/mtg-ai-set-creator`; `.tar.gz`: `~/.local/bin/mtg-ai-set-creator` |
| `LICENSE`, `NOTICE`, `THIRD_PARTY_LICENSES.md` | `/usr/share/doc/mtg-ai-set-creator/` (`.deb`/`.rpm`), beside the app (`.tar.gz`, AppImage); Help ▸ Open Source Licenses… shows them too |

## Updates

- **AppImage**: updates itself, as the Windows and macOS installs do
  ([production-builds.md](production-builds.md#automatic-updates)): it
  looks for a newer release at launch and every 6 hours, downloads it, and
  replaces the AppImage file when you quit. Settings ▸ Updates picks Stable
  or Beta. Updates are on in the betas since v0.1.5-beta.9, the first
  release with an AppImage; Stable's builds say "off in this build" until
  they're turned on there too ([auto-updates.md](auto-updates.md)).
  It trusts the system's certificates (`ca-certificates`, and any your
  network's proxy added with `update-ca-certificates`), so updates work
  where the browser does ([auto-updates.md](auto-updates.md#networks-that-inspect-https)).
- **`.deb` and `.rpm`**: the package manager owns the files, so the app
  doesn't touch them; About and Settings ▸ Updates say "updates via your
  package manager". Download the newer package and install it the same way
  (`sudo apt install ./….deb`, `sudo dnf install ./….rpm`); it replaces the
  old one. There's no apt or dnf repository yet, so `apt upgrade` doesn't
  find new versions by itself.
- **`.tar.gz`**: download the newer one and run its `install.sh` again.

## Uninstalling

```bash
sudo apt remove mtg-ai-set-creator    # .deb
sudo dnf remove mtg-ai-set-creator    # .rpm (sudo zypper remove … on openSUSE)
./install.sh --uninstall              # .tar.gz, from its folder
rm ~/Applications/mtg-ai-set-creator-linux-*.AppImage   # AppImage: delete the file
```

Your sets stay where they are. To remove the settings and caches too:
`rm -r ~/.config/mtg-ai-set-creator ~/.local/share/mtg-ai-set-creator
~/.cache/mtg-ai-set-creator` (the AppImage's downloaded updates wait in
`/var/tmp/velopack/MtgAiSetCreator`).

## Troubleshooting

### It doesn't start

Run it from a terminal (`mtg-ai-set-creator`, or `./…AppImage`) to see
why. A missing library shows as `error while loading shared libraries:
libxkbcommon-x11.so.0` or similar; the `.deb` and `.rpm` install them, the
AppImage and `.tar.gz` expect them on the system:

```bash
sudo apt install libvulkan1 mesa-vulkan-drivers libxkbcommon0 libxkbcommon-x11-0 libxcb1 \
  libwayland-client0 libdbus-1-3                                    # Debian, Ubuntu
sudo dnf install vulkan-loader mesa-vulkan-drivers libxkbcommon libxkbcommon-x11 libxcb \
  libwayland-client dbus-libs                                       # Fedora
sudo pacman -S --needed vulkan-icd-loader vulkan-radeon libxkbcommon libxkbcommon-x11 \
  libxcb wayland dbus                                               # Arch (vulkan-intel or nvidia-utils for those GPUs)
```

"version `GLIBC_2.3x' not found" means the distro is older than glibc
2.35 (Ubuntu 22.04): use a newer one.

### Graphics: Vulkan

The app draws with Vulkan (as Zed does). It needs the Vulkan driver for
your GPU: Mesa's (`mesa-vulkan-drivers`; Arch: `vulkan-radeon`,
`vulkan-intel`) for AMD and Intel, NVIDIA's proprietary driver for NVIDIA
(nouveau's Vulkan, NVK, works on recent Mesa). `vulkaninfo --summary`
(`vulkan-tools`) shows what you have. In a virtual machine or without a
GPU, Mesa's software renderer (lavapipe, in `mesa-vulkan-drivers`) works,
slower: that's how CI runs it.

### Wayland or X11

The app runs on Wayland natively and on X11 (and XWayland). It picks
Wayland when `WAYLAND_DISPLAY` is set. If something looks wrong on one
(window decorations, scaling, the clipboard), try the other: start it
with `WAYLAND_DISPLAY= mtg-ai-set-creator` to use X11.

### Keys and the keyring

API keys (OpenAI, fal.ai) and the GitHub sign-in are kept in your
desktop's keyring through the Secret Service: GNOME Keyring on GNOME,
Cinnamon and others, KWallet on KDE Plasma (with its Secret Service
switched on, the default since Plasma 6), KeePassXC with its Secret
Service integration on. If saving a key says it can't reach the keyring
(a minimal window manager, or a remote session without one), install and
start one (`gnome-keyring`), or give the keys as environment variables
instead (`OPENAI_API_KEY`, `FAL_KEY`; [settings.md](settings.md#api-keys)).
Keys are never written to the settings file.

### The AI agent can't find Codex or Claude

The agent runs the [Codex CLI](https://github.com/openai/codex) or the
[Claude Code CLI](https://docs.anthropic.com/en/docs/claude-code)
([agent.md](agent.md)). The app looks for `codex` and `claude` on its
`PATH`, then in `~/.local/bin` and `/usr/local/bin`. An app started from
the menu may not have your shell's `PATH` (for example npm packages under
nvm): set the path in Settings ▸ Advanced (`codex_bin`, `claude_bin`), or
start the app from a terminal. Sharing on GitHub and the set's history
need [`git`](#git), and the GitHub sign-in `curl` (the `.deb` and `.rpm`
bring both).

### The window is blank or black

The app's fonts are built in, so it's nearly always the Vulkan driver:
see [Graphics](#graphics-vulkan). Starting it from a terminal shows the
driver's warnings, if any.

## Arch

Tested on every release: use the AppImage (it updates itself; needs
`fuse3`, or run it with `--appimage-extract-and-run`) or the `.tar.gz`
and its `./install.sh`. There's no AUR package yet (see below).

## NixOS

Use the AppImage with nixpkgs' `appimage-run`, and [Git](#git), which
`appimage-run` doesn't have:

```sh
nix-shell -p appimage-run git --run "appimage-run ./mtg-ai-set-creator-linux-x86_64.AppImage"
```

or, with flakes, `nix run nixpkgs#appimage-run --
./mtg-ai-set-creator-linux-x86_64.AppImage` with `git` in your
`environment.systemPackages` or profile. Subcommands go after the
file (`appimage-run ./….AppImage render "My Set"`). The first run unpacks
the AppImage to `~/.cache/appimage-run/`.

Tested on every release, x86_64 and aarch64, with nixpkgs 26.11
([below](#how-linux-is-built-and-tested)): the command line and the app's
window. The `.deb`, `.rpm` and `.tar.gz` don't work: NixOS has no
`/lib64/ld-linux…`, so the tarball's binary fails with "cannot execute:
required file not found".

`programs.appimage.enable = true;` with `programs.appimage.binfmt = true;`
in your configuration should let you run the AppImage directly, but it
isn't tested (that needs a NixOS VM, not a container). A Nix package or
flake would be welcome.

## Not yet

- **Flatpak (Flathub)**: planned, maybe. The sandbox is in the way of what
  the app does: running the `codex` and `claude` CLIs and `git` that you
  installed (it would need `flatpak-spawn --host`, which Flathub frowns
  on), and opening set folders anywhere.
- **AUR**: welcome as a community package (from the `.tar.gz` or the
  source).
- **Nix package / flake** for NixOS: welcome too.
- **Snap**: not planned.
- **An apt/dnf repository**, so the system updates the packages by itself.

## How Linux is built and tested

The packages are built on Ubuntu 22.04 (glibc 2.35) on GitHub's x86_64
and arm64 runners by `script/bundle-linux --packages` (the `.tar.gz`, then
`script/package-linux`'s `.deb` and `.rpm`, made with
[nfpm](https://nfpm.goreleaser.com)) and `script/pack-velopack` (the
AppImage, made by Velopack's `vpk`), in `.github/workflows/linux.yml`,
which the release and the Platform check (`gh workflow run ci.yml -f
os=linux-packages`) both run. The build fails if the binary needs a glibc
newer than 2.35.

Each package is then installed in a clean container of Debian 12, Ubuntu
22.04 and 24.04, Fedora (latest), openSUSE Tumbleweed and Arch (x86_64),
and Debian 12, Ubuntu 24.04 and Fedora (aarch64), by `script/smoke-linux
distro`: the `.deb` with apt, the `.rpm` with dnf or zypper, on Arch the
AppImage unpacked with `--appimage-extract` (containers have no FUSE) and
the `.tar.gz`'s `install.sh` (also on Ubuntu 24.04). For NixOS (x86_64
and aarch64), `script/smoke-linux nixos` runs in the `nixos/nix`
container, which like NixOS has no `/lib64/ld-linux…`: it starts the
AppImage through `appimage-run` from nixpkgs 26.11 (the container runs
`--privileged` for its bubblewrap), with Xvfb and Mesa's lavapipe from
nixpkgs too, and also runs the `.tar.gz`'s binary as it is to show it
fails (that step never fails the job). In each it runs the
command line (`--version`, `init` in a folder with spaces, `render` of
the sample set, each card a non-empty PNG, `print` of a booster file to a
PDF), then starts the app on the sample set under Xvfb with Mesa's
software Vulkan and checks it's still running with a window after 15
seconds. The x86_64 AppImage also runs as a person would start it, with
FUSE, on an Ubuntu 24.04 runner that has `fuse3` and no `libfuse2`. The
Platform check's Linux job also runs the app built with the
`screenshot` feature under Xvfb (`script/smoke-linux gui`): the welcome,
a card with its sidebar and the set overview. GPUI can't render offscreen
on Linux, so at each `shot:` step the app says so and holds still, and
the script grabs the display instead; the PNGs are in the run's
`linux-smoke` artifact.
