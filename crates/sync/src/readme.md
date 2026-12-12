# {{title}}

A Magic: The Gathering set made with [Card Set Creator (with AI integration)]({{app_page}}).

## 1. Install the app

See [Download & install]({{app_page}}#download--install). These links
always get the newest release:

{{downloads}}

The app's repository is private for now, so the downloads only work when
you're signed in to GitHub in your browser with an account that has access.

## 2. Open it from GitHub (recommended)

1. Ask the owner to invite your GitHub username as a collaborator, then
   accept the invitation (from GitHub's email, or in the app).
2. In the app: **GitHub ▸ Sign In…**. Enter the short code it shows at
   github.com/login/device and approve.
3. **GitHub ▸ Open from GitHub…**, pick **{{repo}}**
   (click **Accept** first if it's still an invitation), click **Open…**
   and choose a folder.

The app downloads the set and opens it. From then on it syncs
automatically.

## 3. The manual way

Clone it:

```bash
git clone {{clone_url}}
```

or use **Code ▸ Download ZIP** on GitHub and unzip it. Then in the app:
**File ▸ Open Set Folder…** and choose the folder that contains
`set.toml`.

A ZIP copy doesn't sync back. A plain `git clone` syncs only through your
own `git pull` / `git push`. For automatic sync, use **Open from GitHub…**.

## 4. Working together

- **Sync is automatic.** The app syncs when you open the set, shortly after
  you stop editing, every few minutes, and when you click the cloud in the
  status bar (or **GitHub ▸ Sync Now**). The status bar shows **✓ Synced**,
  **↑** changes still to upload, or **↓** incoming changes.
- **Conflicts.** Changes to different fields of the same card are both kept.
  If two people change *the same* field, the **Resolve changes** page opens:
  **Keep Mine**, **Keep Theirs** or **✦ Let AI Merge** (for images, also
  **Keep Both**). Then **Finish and Sync**.
- **History** (⌘Y on Mac, Ctrl+Y on Windows/Linux) shows who changed
  what. Every change is committed under your GitHub name.
- **Power users** can work in the repository with git directly. It's a
  normal repo on branch `main`, and the app picks up whatever it finds.

## 5. What's in this folder

| Path | What it is |
| --- | --- |
| `set.toml` | The set itself: name, code, archetypes |
| `goals.toml` | What the set aims for: size, rarities, colours, curve |
| `card/` | One TOML file per card (name, cost, type, rules, flavor, art) |
| `card art/` | Card illustrations. `name-2.png`, `name-3.png`… are alternate versions |
| `template/` | Card frames, symbols and fonts |
| `lore/` | Markdown pages about the world, story and factions |
| `print runs/` | Physical print sheets the boosters are dealt from |
| `boosters/` | Booster setups |
| `.gitignore` | Keeps the app's local `.mtg/` folder and `export/` out of git |

## 6. Printing and drafting

1. **File ▸ Print…** (⌘P on Mac, Ctrl+P on Windows/Linux).
2. Choose a booster file or a print run.
3. The PDF is saved in `export/print/`. Print it at **100%** (actual size,
   no "fit to page") so the cards come out at real card size.

Boosters are dealt from the print runs, and each printed copy goes into at
most one booster, so a printed stack drafts like a real box. To change the
booster count, foils, extras or paper settings, open the booster file and
use its **⚙** configuration, then generate the boosters again.
