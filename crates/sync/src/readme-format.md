# {{title}}

A constructed format for Magic: The Gathering, with its decks, made with
[Card Set Creator (with AI integration)]({{app_page}}).

## 1. Install the app

See [Download & install]({{app_page}}#download--install). These links
always get the newest release:

{{downloads}}

The app's repository is private for now, so the downloads only work when
you're signed in to GitHub in your browser with an account that has access.

## 2. Open it from GitHub

1. Ask the owner to invite your GitHub username as a collaborator, then
   accept the invitation (from GitHub's email, or in the app).
2. In the app: **GitHub ▸ Sign In…**. Enter the short code it shows at
   github.com/login/device and approve.
3. **GitHub ▸ Open from GitHub…**, pick **{{repo}}**
   (click **Accept** first if it's still an invitation) and click
   **Open…**.

The app puts the format in **Play Mode ▸ Constructed**. From then on it
syncs automatically.

## 3. The sets it needs

Its decks name cards by their set's code. These are the sets it draws from:

{{sets}}

A set you don't have shows as missing in the decks that use it, and its
cards stay in them. Ask the owner to share the set with you too, and open
it in the app.

## 4. Working together

- **Sync is automatic.** The app syncs when you open Constructed, shortly
  after you stop editing, every few minutes, and when you click the cloud
  in the status bar (or **Format ▸ Sync Now**). The status bar shows
  **✓ Synced**, **↑** changes still to upload, or **↓** incoming changes.
- **Conflicts.** Changes to different decks are both kept, and so are
  changes to different parts of one deck. If two people change *the same*
  list, the **Resolve changes** page opens: **Keep Mine**, **Keep Theirs**
  or **✦ Let AI Merge**. Then **Finish and Sync**.
- **History**, beside a deck's Preview and TOML, shows who changed what.
- **Power users** can work in the repository with git directly. It's a
  normal repo on branch `main`, and the app picks up whatever it finds.

## 5. What's in this folder

| Path | What it is |
| --- | --- |
| `format.toml` | The format: its name and the codes of its sets |
| `decks/` | One TOML file per deck |
| `.gitignore` | Keeps the app's local `.mtg/` folder and `export/` out of git |
