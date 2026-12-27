# GitHub: sharing a set and working on it together

A set can live on GitHub, so several people can work on it, each in their
own copy of the app, and every change is kept. You don't need to know
Git, but it must be installed ([below](#install-git)): the app signs in,
uploads, downloads and merges for you with it. When two
people change the same card at the same time, it asks in plain words what
to keep.

A deck collection of Play Mode is shared the same way, with all below:
where this page says a set, it holds for a collection, and what differs is in
[Sharing a collection](play-mode.md#sharing-a-collection).

## For everyone

### Install Git

The app runs the `git` command and doesn't bring its own. Git 2.38 or
newer is needed (older ones can't merge as the app does, "git merge-tree
failed"), and 2.45 or newer is best: older ones may download files one by
one when you open a set.

- **Windows**: [Git for Windows](https://git-scm.com/download/win), or
  `winget install --id Git.Git`
- **macOS**: `xcode-select --install` in Terminal
- **Linux**: the `git` package ([install-linux.md](install-linux.md#git))

The app says so when Git is missing or too old, below the panes and on
the pages that need it, with the button or command for your computer
(**Not Now** puts the notice away for that problem). Cards and decks are
saved either way. Come back to the app after installing, or press **Check
Again**: the history starts by itself, with what you changed meanwhile as
its next version. With a Git older than 2.38 the history works, and
sharing and syncing wait: nothing is uploaded or merged with it.

### Sign in

**GitHub ▸ Share on GitHub…**, **GitHub ▸ Open from GitHub…** or **Settings
(`⌘,`) ▸ GitHub ▸ Sign In…** ask you to sign in first. Help ▸ **Set Up
GitHub…** (or the empty center's **Connect GitHub** card) is a page with
these steps in order (sign in, share this set, open a set from GitHub),
each with its status and button:

- **Sign in with GitHub**: the app shows a short code and a button that
  copies it and opens github.com/login/device. Type the code there and
  approve; the app notices by itself. No password goes through the app.
- **Or paste a personal access token**: a classic token with the `repo`
  scope (**Create a Token…** opens GitHub's page with it ticked), or a
  fine-grained token with *Contents* and *Administration* (read and
  write) on your repositories.

Either way the token is kept in the macOS Keychain (service
`mtg-ai-set-creator`, account `MTG_GITHUB_TOKEN`). **Sign Out** in
Settings (or **GitHub ▸ Sign Out (*you*)**) removes it.

The GitHub menu shows what applies: **Sign In…** when signed out, **Sign
Out (*you*)** when signed in; **Share on GitHub…** for a set not shared
yet, **Open on GitHub**, **Invite People…**, **Sync Now**, **Force
Sync…** (grayed out unless a conflict waits: [below](#force-sync-last-resort))
and **Update README** for one that is; **Resolve Changes…** while a merge
waits for you.
Last, for any set: **Show Set Folder in Finder** (Explorer on Windows) and
**Copy Set Folder Path**, to look at the set's git yourself
(`git status`, `git log origin/main..HEAD` for what isn't uploaded yet).

### Share a set

**GitHub ▸ Share on GitHub…** (also in the set switcher, `⌃R`, and the
**☁ Share** button in the status bar):

- **Create and Share** makes a new **private** repository under your
  account, named after the set ("Draft Night" → `draft-night`; change it
  if you like), and uploads the set with its whole history.
- **Link** uses a repository you already have (`owner/name` or its
  address). An empty one is filled; one that already holds this set is
  merged with it.

Sharing adds a `README.md` to the set if it has none: what the set is and
how to install the app, open the set from GitHub, work on it together and
print it, with the repository's name and address filled in, so people you
invite know what to do ([The README](#the-readme)).

Then **Invite People…** (GitHub menu, or the dialog's button): type a GitHub
username. GitHub emails them an invitation; the dialog lists who has
access and who hasn't accepted yet (**Cancel** takes an invitation back).

### Duplicating a set

**File ▸ Duplicate Set…** copies the open set into `~/Documents/MTG Sets`
under a new name and code ([features.md](features.md#workspace)), with a
history of its own: the copy has no link to the original's history or
repository, and the original is left as it is. In the dialog:

- **Share on GitHub as a new repository** (checked when you're signed in
  and the original is shared; "Sign in to GitHub to share it" otherwise)
  makes a new private repository named after the copy (the same rule as
  Create and Share), uploads the copy and writes its README.
- **Invite people**: GitHub usernames to invite once it's made, prefilled
  with the original's collaborators and pending invitations (when GitHub
  lets you list them: only the owner can). An invitation that fails is
  listed in the dialog (the copy is made and open all the same); try it
  again with **Invite People…**.

The repository is made before anything is copied, so a name GitHub
refuses (one you have already) leaves nothing on disk: change the name and
try again.

### Open a set someone shared with you

**GitHub ▸ Open from GitHub…** lists your repositories that hold a set (a
`set.toml` at the top) or a deck collection (a `collection.toml`, or only a
`format.toml` from before that file, marked
"collection", which goes into the Play library), newest first, and invitations waiting for you to
sets (**Accept**). **Open…** asks where to put it, downloads it and opens it.
Where that folder already has the set (opened there before), it isn't
downloaded again: the copy there syncs first, so GitHub's newest commits
come in, and opens.
"Show all repositories" lists the others too, and a box takes
`owner/name` or an address for one not listed.

While it downloads, the dialog shows "Downloading *owner/name*", the
step it's on and a bar: "Checking your access…", "Connecting…",
"Downloading the history", "GitHub is getting the files ready…",
"Receiving files 42 % · 199 MB · 21 MB/s", "Unpacking…", "Writing
files", "Opening the set…". The percentage is git's, of files rather
than bytes, and the total size isn't known before, so the megabytes
count up without an "of". **Cancel** (or closing the dialog) stops the
download and removes what it downloaded.

Only the newest version of each file is downloaded (a *partial clone*,
`git clone --filter=blob:none`): a set whose art changed often can be
far bigger with every old version (fc-io/swe: 2.0 GB and 101 seconds
with them, 450 MB and 27 seconds without). The list of versions (every
commit, and which files each changed) comes too, so the History tab
lists them all; an old version's file comes from GitHub when you first
look at it there, or when the agent reads a card's last versions (one
download per card). Offline, the History tab says "This old version
isn't downloaded yet, and GitHub can't be reached" instead (pick it
again to try again), and the agent goes without that card's old
versions. Syncing works as before: a merge downloads the few old
versions it needs, and so does Force Sync's count. A set shared from
your computer, or cloned with plain `git clone`, has every version and
is unaffected.

GitHub invites you to repositories, not sets, and a private repository's
files can't be seen until you accept, so an invitation counts as a set's
when the repository's description says "a Magic set made with MTG AI Set
Creator", as the ones **Share on GitHub…** creates do. Invitations to any
other repository (a set linked to a repository made elsewhere, or
something that isn't a set at all) show only with "Show all
repositories".

### A set you cloned yourself

A set downloaded some other way than **Open from GitHub…** (`git clone`,
GitHub Desktop, VS Code's Clone Repository, a copied folder) has its
`.git` and its GitHub remote, but the app doesn't sync it until you say
so. When such a folder opens (its own repository, not a folder inside a
bigger one, `origin` on github.com, a `set.toml` at the top), the status
bar shows **☁ GitHub copy · turn on syncing** and a banner asks once:
"This folder is a GitHub copy of *owner/name*. Turn on syncing to keep
it up to date with the others?" **Not Now** hides the banner for that
set (kept in its `.mtg/session.toml`); the status bar item and **GitHub
▸ Turn On Syncing…** still offer it.

**Turn On Syncing** asks you to sign in first if you aren't. Then it
marks the repository as a shared set, puts your GitHub name on its
commits, points `origin` at the `https://` address (an `ssh` remote
would need keys the app doesn't use), writes the `.gitignore` if there
is none, and syncs at once: changes you hadn't committed go up with the
first sync, merged as usual. If you may only read the repository it
still turns on, read-only ([below](#opening-a-set-you-cant-edit)). The
folder must be on the `main` branch: on another branch, or none (a
detached HEAD), it says so and changes nothing. A history the app kept
for the folder before (`.mtg/history.git`) is left as it is
(`sync::setup::github_copy`, `turn_on`).

### Opening a set you can't edit

Before downloading, **Open…** asks GitHub whether you may push to the
repository. If not (you aren't invited, or only have read access), it
says "You can open it read-only: your changes won't upload until the
owner invites you", and **Open Read-Only…** goes on.

A read-only set still syncs one way: others' changes keep coming in.
Yours are saved and committed on this computer (**↑ N** counts them),
but nothing is pushed. The status bar shows **👁 Read-only · ask the
owner to invite you**; clicking it explains this, names the owner, links
to the repository on GitHub and has **Check Again**. Signing in again
doesn't help: the owner invites you with **GitHub ▸ Invite People…**.
Once you've accepted, the next check finds you can push, your waiting
changes go up and the status is back to normal.

The app asks GitHub (`can_push`) when the set opens, after a push is
refused, on each sync while it's read-only (pushing only once it may)
and when you click the status; the answer is kept for the session. A
push GitHub turns away with "Permission to owner/repo.git denied to you"
or "Write access to repository not granted" (a 403) counts as read-only,
not as a refused sign-in (`sync::git::is_no_write_access`).

### Syncing

A shared set syncs by itself:

- when it opens, and when you switch to another set or quit;
- a couple of minutes after you stop editing (Settings ▸ GitHub ▸
  *Minutes after the last edit*);
- every five minutes, to bring in what others did;
- when you click the cloud in the status bar (or **GitHub ▸ Sync Now**).

The status bar says how things stand:

| It shows | Meaning |
| --- | --- |
| **✓ Synced 2 min ago** | Up to date with GitHub |
| **↑ 3 changes** | Your changes not yet uploaded |
| **↓ 2 incoming** | Others' changes not yet brought in |
| **⚠ 1 conflict waiting · 2 days** | You and someone else changed the same file, and how long it has waited: click to choose ([When you both changed the same thing](#when-you-both-changed-the-same-thing)) |
| **⚠ A git merge in this folder isn't finished** | Someone ran `git merge` or `git pull` (or a rebase: "git rebase") in the set's folder and left it half-done: click for what to do ([Merging with your own tools](#merging-with-your-own-tools)) |
| **☁ Offline · ↑ 1** | GitHub can't be reached; your edits are kept and go up later |
| **⚠ Sign in to sync** | GitHub refused the sign-in: sign in again |
| **👁 Read-only · ask the owner to invite you** | You can pull but not push: your changes stay here until the owner invites you ([Opening a set you can't edit](#opening-a-set-you-cant-edit)) |
| **☁ GitHub copy · turn on syncing** | A clone of a GitHub repository that doesn't sync yet: click to turn on syncing ([A set you cloned yourself](#a-set-you-cloned-yourself)) |
| **☁ Share** | Not shared yet: click to share |

Changes that come in show at once in the open tabs. Each change you make
is saved under your GitHub name with a message like "Edit
card/serra_angel.toml", so History (`⌘Y`) shows who did what.

### Review comments

A card's review thread ([card-format.md](card-format.md#review-threads))
is a file per comment in `reviews/`, named by when and by whom, so two
people commenting on the same card at once each add a file of their own:
a sync takes both, never a conflict, and both people end up with the
whole thread. The flag both set is the same line (`flag = true`), which
merges by itself too. Commits of comments alone read "Comment on
card/serra_angel.toml".

Someone on an older version of the app still writes a flag's note in the
card (`flag = "Too strong?"`). The next time a newer app opens or syncs
the set, it moves the note into the thread as its first comment, by
whoever's commit added it, and sets `flag = true`, in one commit, "Move
flag notes into review threads". When two people's apps do that at once,
both write the same comment file (named by the card and the note), so
the sync merges them as one, with no conflict
([card-format.md](card-format.md#flag-notes-from-older-versions)).

### When you both changed the same thing

Most of the time nothing needs doing: if you changed a card's rules text
and Anna changed its flavor text, both changes are kept. Only when you
both changed **the same field** (or the same image) does the app ask,
in **Resolve changes**, which opens by itself:

> **Serra Angel**: you changed the rules text and the toughness, Anna
> changed the rules text, the flavor text and the power

- For a card, each field you both changed shows **yours** beside
  **Anna's**: **Keep Mine** or **Keep Theirs**, field by field. The
  fields only one of you changed are already merged (the page lists
  them). Collector numbers never ask: the app numbers cards itself, so
  when you both renumbered differently yours stand until the merged set
  is renumbered ([set-format.md](set-format.md#collector-numbers)).
- Or for the whole card: **Keep All Mine**, **Keep All Theirs**, or **✦
  Let AI Merge**: the agent (Codex or Claude, as in the agent panel)
  gets the three versions and writes one card that keeps what each of
  you meant. Its card is shown first: edit it if you like, then
  **Accept** or **Reject**. It must be a valid card to be accepted. The
  AI buttons show only with an AI connected (as the welcome and the
  agent panel say); with just the built-in helper there are none.
- **✦ Let AI Merge All**, at the top when two files or more can be
  merged by the AI: asks it about each card or TOML file not settled
  yet, two at a time ("Merging 2 of 5…", with **Cancel**). Each answer
  waits on its file to accept, edit or reject; nothing is accepted for
  you, and a file the AI couldn't merge says so while the rest go on.
  Images and deleted files keep their own choices.
- An image both changed: **Keep Mine**, **Keep Theirs** or **Keep Both**
  (theirs becomes the card's next art version, `serra_angel-2.png`, so
  nothing is lost).
- A file one of you deleted while the other changed it: keep it (with
  the changes) or delete it.

Each choice is saved at once. **Finish and Sync** (once every file says
✓ settled) saves your choices and uploads them. **Resolve Later** closes
the page, and only the files in conflict wait:

- **Everything else keeps syncing both ways**: your other edits go up,
  others' come in, as usual.
- **Each file in conflict keeps your version here and theirs on
  GitHub** until you choose. Nobody gets a half-merged file, and your
  version doesn't overwrite theirs. You can keep editing yours.
- If they change that file again meanwhile, the page shows their newest
  version (choices for that file start over). If another file comes into
  conflict, it joins the same page. If you change yours to match theirs,
  it settles by itself.
- The status bar says how long it has waited (**⚠ 1 conflict waiting ·
  2 days**); click it to come back. A set that opens with a conflict
  waiting says so in a bar above the status bar, with **Resolve Now**
  and **Force Sync…**.

### Force Sync (last resort)

When you'd rather not go through the files one by one, **Force Sync…**
(GitHub menu, right after Sync Now; the palette; the Resolve page; the
waiting-conflict bar) settles every waiting file at once with one side's
version. It's enabled only while a conflict waits.

It suggests the side that changed more since you last had the same
files (the common ancestor): each file added, changed or deleted counts
1, plus each field changed in a TOML file and each line changed in
another text file (images count as the file alone). On a tie, theirs
wins: it's what GitHub already has. Nothing happens before you confirm:

> Force Sync: Anna's changes win (14 changes vs your 3). In the 2 files
> you both changed, your versions are replaced by Anna's:
> card/serra_angel.toml, card art/x.png. Everything else from both of you
> is kept.

**Use Anna's** (the suggestion, highlighted) or **Use Mine** to overrule
it, or **Cancel**. Then:

- Only the files in conflict change: each takes the chosen side's version
  (deleted, if that side deleted it; an image is that side's, not both).
  Every other change from both of you was already merged and stays.
- It's then a normal Finish and Sync: one commit, "Force sync: keep
  Anna's versions of 2 files", on top of the merge, then a push. Nothing
  is force-pushed and no history is rewritten.
- The versions replaced stay in the history (they're in the commits it
  merged): find them in History (`⌘Y`) and bring them back from there.
- The conflict is gone, the held files are released, and both of you
  have the same files after your next syncs.

## The sample set

File ▸ Open Sample Set downloads the sample set from a GitHub release of
this repository, with your sign-in while the repository is private
([sample-set.md](sample-set.md)).

## Settings

Settings (`⌘,`) ▸ GitHub ([settings.md](settings.md)):

- the account: who is signed in, **Sign In…** / **Switch Account…**,
  **Sign Out**;
- **OAuth App client ID** (`github.client_id`): what "Sign in with GitHub"
  uses; the app's own is built in, so leave it alone (see below); empty:
  paste a token instead;
- **Sync automatically** (`github.auto_sync`, on) and **Minutes after the
  last edit** (`github.sync_delay`, 2).

## The OAuth App ("Sign in with GitHub")

The device flow goes through an OAuth App registered on GitHub: "MTG AI
Set Creator", under `fc-io`, with Device Flow on and tokens that don't
expire. Its client ID (`Ov23li1nv3q4Qf9BOCfZ`, public, not a secret) is
built in (`sync::github::CLIENT_ID`), so there is nothing to set up.

The app asks for the `repo` scope (private repositories: create, push,
invite).

**A fork with its own OAuth App** (GitHub: **Settings ▸ Developer
settings ▸ OAuth Apps ▸ New OAuth App**, callback URL anything, tick
**Enable Device Flow**; no client secret is needed) can build its client
ID in instead (`MTG_GITHUB_CLIENT_ID=Ov23li… script/bundle-mac`; it
becomes the setting's default), or anyone can put one in `settings.toml`
(or `MTG_GITHUB_CLIENT_ID` in the environment):

```toml
[github]
client_id = "Ov23li…"
```

## For power users

### How it's stored

A set that isn't shared keeps its history in `<set>/.mtg/history.git`
([development.md](development.md#history)). **Sharing moves that history
into a normal `<set>/.git`** (every version kept; the old folder goes to
the Trash), marked `mtg.sync = true` in its config, so the app commits
there from then on and any Git tool works on it. A set opened from GitHub
is a normal clone with the same mark. The branch is `main`, the remote
`origin` (`https://github.com/<owner>/<name>.git`), tracking set up so
`git pull` and `git push` work in a terminal.

A `.gitignore` is added: `.mtg/` (the app's session, caches, archive, agent chats and
merge state), `export/`, `.DS_Store` and `*.partial`.

Commits carry the GitHub account's name and its private email
(`<id>+<login>@users.noreply.github.com`), set in the repository's own
config (`user.name`, `user.email`). The agent's changes are committed
under the name of the person who asked for them, with trailers naming
the AI (`Agent: codex`, `Model: …`, `Reasoning: …`, `Tool: …`,
`Requested-by: …`, `Prompt: …`; [agent.md](agent.md#who-asked-and-which-ai)). Syncing
merges and never rebases, so authors and trailers arrive unchanged: a
collaborator's Set News and History show "Anna via Agent (Codex
gpt-5.2-codex · high)" for an answer Anna asked for, and Anna sees "You via
Agent (…)". Agent commits from before this was recorded have the author
"Agent" and read "Agent".

**A set inside another Git repository** (like `examples/sample-set`,
inside the app's own) can't get a `.git` of its own without confusing the
outer one, so sharing it is refused; the dialog offers **Share a Copy…**:

1. you pick a folder (the copy is `<folder>/<set folder's name>`, which
   must not be there yet);
2. **Create and Share** or **Link** as for any set; the set is copied
   there with its history, the copy is shared and synced
   (`sync::setup::share_copy`);
3. the window switches to the copy, which goes first in the recent sets
   (File ▸ Open Recent), and the status bar says "Now working in the
   shared copy at … (the original is unchanged)".

The original is left as it was, still in the recent sets; its later edits
don't reach the copy.

### What a shared set never brings

A clone or a sync brings whatever the repository has (cards, art, lore,
the README), but **never a symbolic link** ([below](#links-in-a-shared-set)),
and never the app's own folder: **`.mtg/` never comes from GitHub**, in any letter
case (`.MTG/`, `.Mtg/`) or other name a disk takes for it (`.mtg.`,
`.mtg:stream`, the Windows short name `MTG~1`), nor a link named `.mtg`. That folder is each
computer's own (the session, caches, the lock, the archive, agent chats,
Play Mode's snapshots, an unshared set's history), and the app trusts
what is in it, so nobody may put files there through the repository, nor
a link that would send the app's writes and deletions out of the set. The
app never commits it either: the `.gitignore`, and for files a repository
already tracks there, a pathspec on every commit (`card::app_dir`).

- A clone or sync whose incoming commit has `.mtg/` entries (someone
  committed them with their own Git) checks out, fast-forwards to or
  merges a commit on top of it that leaves them out: "Leave out .mtg/,
  each computer's own app folder", by the app, listing what it left out.
  It goes up with the next push, so GitHub's copy loses them too; nothing
  is rewritten, and they stay in the history. A partial clone doesn't
  even download them. The status bar says what was left out: "Left out
  .mtg/x from GitHub: .mtg/ is the app's own folder on each computer and
  never comes from a shared set" (`sync::app_dir`). Someone who may only
  read the set can't push that commit: while GitHub's copy still has
  `.mtg/` entries, each change from GitHub comes in as GitHub's commit
  with one such commit on top, made the same way on every computer, not
  a merge each time.
- A set cloned by an older version that took them, or updated with a
  plain `git pull`, stops tracking them on its next sync, and the status
  bar says so too: the files stay in the folder (ignored from then on, the
  app's own again), but links are removed first, before the app writes
  anything there (never what they point to).
- **A computer still on an older version loses the tracked files** when
  it next syncs after that commit went up: it fast-forwards or merges to
  a commit without them, and git deletes them from its folder (it had
  been committing them, so they were unchanged). They stay in the
  history (in Terminal: `git checkout <commit>^ -- .mtg/<path>` with the
  leave-out commit). Only files GitHub's copy tracked under `.mtg/` go;
  the rest of that computer's `.mtg/` (the usual case: the `.gitignore`
  leaves `.mtg/` out) is untouched. Under those older versions every
  computer was already replacing those files with the others' versions
  on each sync.
- A `.mtg` that is itself a link is removed before the app writes
  anything in a set it opens (taking the set's lock, opening its history),
  and the app makes a folder of its own in its place; what the link
  pointed to is left as it was. So is every link in `.mtg/`, and
  anything there that is neither a file nor a folder (a named pipe at
  one of the history's objects would hang Git for good): the app makes
  none (`card::app_dir::clear_links`). Each is found by the type its
  folder's listing gives, with no look at every file on its own, once
  per opening: the set's lock reads `.mtg/` but the history's
  repository, opening the history reads that. A shared set's `.git`
  with a pipe among its objects is refused as one with a link.

### Links in a shared set

The app's clones and syncs never make a symbolic link in a set's
folder: a link in the repository arrives as a small text file holding
where it points (`card art` holding `/Volumes/Art`), as Git for Windows
does by default. A linked folder would send the app's saves, renames
and moves wherever it points, and a set from GitHub could name any
folder (`sync::links`; Git's `core.symlinks=false`, pinned on every
command on a shared set's repository, whatever its own config says).
A clone, a sync, and the app's Abort for a merge started by hand
(`git merge --abort` puts links back as these files too) each say in the
status bar what wasn't created, after any notice of new conflicts, which
comes first; paths and targets from the repository are shown cut to 200
characters with control and direction characters replaced, and a target
over 4 KB isn't read at all: "A link in this set's
repository was not created: card art → /Volumes/Art; each is a small
text file holding where it points, as the app never makes a link from
GitHub. To use one here, put a folder of your own in its place: it
stays on this computer and isn't uploaded (a link of your own there goes
up to GitHub for everyone, replacing this one, unless it points where
this one does)". Until you put a folder of your own there, or a link to
the very place this one names (your own copy at `/Volumes/Art`), the art
it would hold is missing and a save into it fails, since a file holds
the folder's name (the error says it is this file and where the link
points). A folder of your own there is held back
([below](#a-folder-in-a-links-place)). A link of your own pointing
anywhere else is your change: the history records it, as Git does with
links on (`core.symlinks=true` for the history's staging), and the next
sync replaces the link on GitHub with yours, a path on this computer,
for everyone.
The repository's config then says `core.symlinks=false` (unless it
names a value of its own), so your own Git agrees.

Your own links keep working, and the app never changes what one is in
the repository:

- A link Git doesn't track yet is committed as a link, not what it
  points to.
- A link checked out as a link before (every clone made on macOS or
  Linux before this) stays one: Git rewrites no file that didn't
  change. Only when someone changes that link on GitHub does a sync
  replace it with the text file.
- A text file the app wrote, unchanged, is left as the link it stands
  for: editing other files and syncing pushes nothing about it. Replace
  it with a link of your own to the same place and nothing changes on
  GitHub. A link elsewhere is a change of yours, and the next sync
  commits it for everyone like any other. A folder of your own there
  is not: it is held back ([below](#a-folder-in-a-links-place)).
- A file where the repository has a link, with anything else in it
  (that text file edited, even a line end added; or, in a clone with
  real links, a page the app saved over a linked one) is committed as
  the file it now is, for everyone: nobody edits a link by typing into
  a text file.

The pin is on `status` too, where it makes an unchanged text file read
as no change. The history's staging and commits (`add`, `commit`) run
with `core.symlinks=true` instead, leaving out the unchanged text
files: with the pin there, Git would record a file at a link's path as
a link holding the file's bytes, which a plain clone can't check out
("File name too long"), and every sync would push it
(`card::history`'s `links`).

#### A folder in a link's place

A real folder you put where the repository has a link (the text file
`card art` deleted and a folder `card art` made, your art in it) stays
on this computer: the app reads and writes art in it as in any folder,
but none of it is uploaded, and the link stays as it is on GitHub for
everyone (`sync::link_folders`). To Git the folder is the link deleted
and every file in it added; the app's commits leave the path out, files
and all (the same list as the unchanged text files above, by pathspec:
`git add -A -- . ':(exclude,literal)card art'`), and the sync's "↑"
count doesn't count them. A link of your own there (to a folder
anywhere) is not this case: it is your change, committed and pushed as
your link.

The status bar says so when the folder first appears and again whenever
it holds a file it didn't when last said (new, or changed since: what a
sync would otherwise have uploaded), not at every sync, where it would
hide what else a sync has to say: "“card art” is a link in this set's
repository, and the folder you put in its place stays on this computer:
it isn't uploaded, and the link stays as it is on GitHub (a link of
your own there instead would go up for everyone, replacing this one,
unless it points where this one does)". The
sync status says it all along, as long as the folder is there, without
a sync (the status is read when the set opens and after each edit):
"📁 1 folder kept here" beside its words, and which folder in its
tooltip, so a folder that isn't on GitHub can be found a month later.
What was said is kept in `.mtg/sync/kept-folders`: hashes, no names,
bound to where the set is, so a copy of that file from elsewhere (a ZIP
of a set folder) can't silence a note; it only decides whether to say
it again, never what is held back (the index and the disk decide that),
lines that aren't two hashes are dropped, a link there is replaced, not
written through, and it is removed once no folder is held back. A card
that names art in the folder shows it here, but not on anyone else's
computer: the app doesn't warn about a committed card whose art isn't in
the repository, for this folder or any ignored or untracked art.

When their commits change the link, your repository follows them and
the folder stays.

When their commits put a file where the link was, that file comes into
your repository but isn't written here, since your folder is in the way:
the index marks the path for Git to leave alone (`git update-index
--skip-worktree`), so no commit, the app's or your own Git's, records
their file deleted or your folder over it, and the folder stays held
back. The status bar says: "GitHub now has a file “card art” where the
link was, and the folder you put there stays on this computer: it isn't
uploaded, and their file stays as it is on GitHub, but it can't be here
while your folder is (what uses it here doesn't find it). To use their
file, move your folder out of the set's folder: the next sync puts their
file in its place. To replace their file with your folder for everyone
instead, run in Terminal, in the set's folder: git rm -q --cached
--sparse -- 'card art' && git add -- 'card art'" (the name quoted for
the shell, and marked `:(literal)` where Git would read it as a pattern;
where the name shown can't be the real one, cleaned or cut, the note
says what to do in words instead of a command). Once the folder is gone, the next sync
writes their file and Git looks at the path again; a file or link of
your own put there instead is your change.

When someone removes the link on GitHub, the folder stays held back:
the sync that brings the removal in first writes a line of the app's
own for it in the repository's `.git/info/exclude` (between two marker
lines; the app touches only those, and escapes the name for that file),
before anything moves, so Git leaves what isn't tracked in the folder
out of every status and every `add`, the app's commits (at each edit,
at opening the set, in a sync that has to try its push again) and your
own Git's alike. It says: "GitHub no longer has the link “card art”, and
the folder you put in its place still stays on this computer: it isn't
uploaded. To upload it for everyone, move it out of the set's folder,
sync, and put it back". When they put files under that path, the sync
takes theirs: their files are written into your folder and sync as any
(Git tracks them), while your own files there (the ones Git doesn't
track) stay held back: "… your own files in it still stay on this
computer: they aren't uploaded. To upload them for everyone, move them
out of the set's folder, sync, and put them back (GitHub's stay)". The
hold ends at a sync where the folder holds nothing of yours (`.DS_Store`
and `*.partial` aside): moved out, or emptied of your files; what you put
there after goes up with the next sync. A line someone else put in that
block can only keep a folder from going up, and the sync status's
tooltip names every folder held back, as the notes do: one with nothing
at that path in the set's history (a line from elsewhere) is told as
"The folder “notes” is kept on this computer and isn't uploaded: the app
holds it back", with the same way to release it; where GitHub removed a
file of theirs that was in your folder's place, the note says the file.
Lines outside that block, in `info/exclude`, are the app's own: it
writes the file again whenever it opens the set, so a `*` or `card/`
someone put there is gone by then.
A file (or link) of yours with the name of one of theirs
is moved aside first, to a name nothing has on either side: art is
numbered past every version either side has (`Wolf.png` to `Wolf-2.png`,
or `Wolf-4.png` when `-2` and `-3` are taken), a name without an
extension gets `-2`, `-3`, …. The status bar says so: "Your “card
art/Bear.png” was renamed “card art/Bear-2.png”: GitHub's file of that
name came in where it was, so a card naming “card art/Bear.png” shows
GitHub's now". The only thing ever removed is a moved-aside copy of a
file with their file's very bytes. Something of yours that their files
can't come in over (a folder of yours where they have a file, or a file
of yours where they have a folder) stops the sync before anything
moves, and the status says which to rename: "“card art/Up.png” is a
folder of yours here, and a file on GitHub, which can't come in over it:
rename or move your folder “card art/Up.png”, then sync again". Should
Git refuse the move all the same, everything is put back (the link in
the index, any file moved aside) and the status says "couldn't bring in
GitHub's changes past your folder “card art”: " and Git's words, never
"Sign in to sync" for a "denied" in them.

To replace the link with your folder for everyone, tell your own Git in
Terminal, in the set's folder; the next sync commits and pushes it:

```sh
git rm --cached "card art"
git add "card art"
```

On Windows, Git for Windows makes no links unless `core.symlinks` is
true in the config it reads and Windows lets the account make links
(Developer Mode, or Git run as administrator). The app's Git reads only
the set's own `.git/config`, so before this its syncs on Windows made
links only in a set whose own config said `core.symlinks=true`; now
there too they bring text files, and that setting stays as it is. Links
your own Git made in a set's folder (with `core.symlinks=true` in your
own Git config, and the right to make links) are real links, and they
stay links, as on macOS and Linux; one that changes on GitHub then
arrives as a text file. Your own Git, with links on, sees such a text
file as a change: don't commit it with your own Git. A link to a folder
is a directory link on Windows (Git makes one when the folder exists at
checkout; a target starting with `\` stays a file link); where the app
removes links (in `.mtg/`) it removes either kind, never what it points
to.

### What the app won't use

A set folder can come from anywhere (a GitHub "Download ZIP", a folder
someone hands over, a shared Dropbox folder), and Git reads a
repository's own settings and files whatever the app tells it, so a
folder's repository could make Git run a program (a `filter`, a
`textconv`, a merge driver, a config hook `hook.<name>.command`, a
file-system monitor, an `ssh` command), send your GitHub sign-in through
another host (a proxy with certificate checks off), or write outside the
set (a link in its folder). The app's Git does none of it
(`card::git_safety`):

- Every command pins what a fixed setting could ask for: no hooks, no
  file-system monitor, no signature checks (they run `gpg`), no command
  for alternates or password prompts, no credential helper, no bundle
  downloads (`fetch.bundleURI`) and no promisor remote a server
  advertises, never into a submodule or a
  repository inside the set's folder, and **https or ssh only** (`http`
  too): not `git://`, a local folder or `ext::`, which run programs.
  Git runs in the set's folder, so only rooted entries of your `PATH`
  count (`/usr/bin`, `C:\Windows`, `\\server\share`): an empty or
  relative one (`PATH=:/usr/bin`, `.`, `C:bin`) would run a `git` or
  `ssh` file the set brought, and a `PATH` with no rooted entry, or
  none, becomes the system's own. The same goes for an `SSH_ASKPASS`, `GIT_SSH` or
  `GIT_SSH_COMMAND` that names its program by a relative path (`bin/x`,
  `.\x`, `C:x`); a rooted one (Git for Windows' `/mingw64/bin/...`) or
  a bare name, which is looked up on `PATH`, is used. Of a
  `GIT_SSH_COMMAND`, the program is judged after any `NAME=value`,
  `env` or `exec` in front; one the app can't tell without being a shell
  (an operator such as `;` or `|`, an expansion such as `$PWD`, an
  option to `env`) is left out and the app's own ssh used. A relative
  path in its arguments (`-F config`, `-i key`, a `ProxyCommand`) is
  yours to get right: Git runs it in the set's folder, as the app always
  has.
- A set whose `origin` is an ssh address (`git@github.com:owner/name.git`,
  `ssh://…`) syncs with your own ssh setup: `~/.ssh/config`, your keys
  and ssh-agent, and `GIT_SSH_COMMAND` or `GIT_SSH` if the app starts
  with them in its environment (your global Git config is ignored, so
  not a `core.sshCommand` there). ssh never asks on the terminal the app
  may have started from: it asks your own `SSH_ASKPASS` when your
  environment names one (a passphrase dialog such as ksshaskpass or
  ssh-askpass, as before), else nobody (`/dev/null`, which it can't
  run), so a host key it hasn't seen, or a key's passphrase with no
  agent holding it, makes the sync fail at once with ssh's message.
  Answer those once in Terminal (`ssh -T git@github.com`, `ssh-add`);
  the sync's message says so. A connection that stalls has no time
  limit over ssh (that would take an option on your own ssh command
  line): the sync waits until the network gives up.
  The GitHub token goes only with a command whose remote is https on
  github.com (`card::git::token_env`, for the sync's fetches and
  pushes, a clone, and a partial clone's downloads of old versions):
  never with an ssh one, not even in ssh's environment. When your
  environment names no ssh command (`GIT_SSH_COMMAND`, or `GIT_SSH`
  as TortoiseGit and PuTTY set it for plink: both are yours, as they
  are, unless they name their program by a relative path, which Git
  would look for from the set's folder), the app's ssh adds `-o StrictHostKeyChecking=yes -o ForwardAgent=no -o
  ClearAllForwardings=yes -o PermitLocalCommand=no` to what
  `~/.ssh/config` says: it authenticates only to a host your ssh
  already knows (checked before any key is offered), so a set naming a
  host you never used fails with "Host key verification failed" before
  that host sees a key, and it never forwards your agent or anything
  else, nor runs a local command, whatever your config says for the
  host a set names. A set can still name a host you do know (any in
  `~/.ssh/known_hosts`): that host then sees your public keys and gets
  the set's pushes.
- A sync goes only where `remote.origin.url` says, the address the
  app shows: a repository whose own settings send fetches or pushes
  elsewhere (`remote.origin.pushurl`, `url.<base>.insteadOf` or
  `pushInsteadOf`, a second `url`) doesn't sync, and the message names
  them, unless the other address is the same GitHub repository over
  https or ssh (an ssh `pushurl` for an https `origin` is fine; plain
  `http://` never counts). An `origin` that is itself an `http://`
  address doesn't sync either: it isn't encrypted and gets no sign-in
  (a private repository would fail as if signing in were wrong, and a
  push always would), so the sync says "this set's address, http://…,
  is plain http, … Point it at https://github.com/owner/name.git". Opening the set's
  history checks the same, since a partial clone downloads old
  versions from `origin` as they are read
  (`card::git_safety::origin_addresses`).
- Every setting Git 2.54 lists whose name says it may run a program,
  contact a host or read a path is classified in
  `crates/card/src/git_settings_reviewed.tsv` (pinned, refused, never
  read by the app's commands, harmless, or a known gap), with Git for
  Windows' own settings and Git 2.56.1's new ones (GitHub's Linux
  runner) from their documentation. A test fails, naming
  them and saying what line to add, when the installed Git (a
  developer's, each CI platform's) lists one that isn't there; a
  placeholder may be spelled differently (`<name>`, `<remote>`).
- On a shared set's repository Git starts no housekeeping of its own
  (`maintenance.auto` and `gc.auto` are pinned off): under the set's
  own `gc.*` and `maintenance.*` settings it could run a program
  (`gc.recentObjectsHook`, which is refused) or prune objects at once
  while the app writes ones it is about to commit. Each sync that goes
  through packs the repository itself when it needs it, and only packs
  (`git repack`, at Git's default thresholds of 6,700 loose objects or
  50 packs, under Git's packing defaults, in the foreground;
  `sync::engine::housekeep`): it never runs `git gc`, so it expires no
  reflog, prunes no unreachable object and forgets no worktree or rerere
  record, whatever the set's settings say. Your reflog after a reset or
  rebase stays as your own Git's housekeeping leaves it, under your own
  settings. The app's own history keeps Git's usual housekeeping.
- The app's own history, `.mtg/history.git`, is the app's on every
  computer: each opening puts its settings back as `git init` writes
  them if they hold anything else, and removes the files that make Git
  read from elsewhere (`commondir`, `objects/info/alternates`,
  `info/attributes`). A set moved, restored or copied to another
  computer keeps its history.
- A shared set's `.git` is yours, so the app changes nothing there; but
  while its settings hold what no command line can override (a filter,
  diff or merge driver or a hook under a name of its own, an
  `include.path`, a proxy, TLS or cookie setting, a setting that hands
  your Windows or Kerberos sign-in to a server (`http.emptyAuth`,
  `http.allowNTLMAuth`, `http.delegation`), promisor remotes a server
  may add (`promisor.acceptFromServerUrl`), a `protocol` rule, a
  remote helper `remote.<name>.vcs`, a promisor remote other than
  `origin`, a `gc.recentObjectsHook` or
  `gc.repackFilter`, an ssh program of its own
  `core.sshCommand` or way of calling ssh `ssh.variant`) or its folder
  a link (outside `hooks/`), the app won't open its history or sync,
  and says which and, for what people set on purpose, what to do
  instead (`card::git_safety::refusal`); `git config --unset-all
  <name>`, in Terminal in the set's folder, removes a setting:
  - **Git LFS** (`filter.lfs.*`, from `git lfs install --local`): the
    app doesn't support Git LFS, so use Git with Git LFS yourself for
    that set, or keep it in a repository without LFS.
  - `core.sshCommand`, `ssh.variant` (often set to pick a key, or one
    of several GitHub accounts): pick the key in `~/.ssh/config` (a
    `Host github.com` entry with an `IdentityFile` line), or in
    `GIT_SSH_COMMAND` (`ssh -i ~/.ssh/<key>`) in the environment the
    app starts in: a folder from elsewhere could name any program
    there, and honoring yours would mean honoring theirs.
  - A proxy (`http.proxy`, `remote.<name>.proxy`): set it in the
    environment instead (`https_proxy`), which the app's Git uses
    (tried), with GitHub's certificate still checked.
  - `include.path`, `includeIf`: put what you need from the included
    file in the repository's own config.
  - A merge, diff or filter driver or a config hook (`merge.ours.driver`
    and its `merge=ours` in `.gitattributes`, say): the app merges,
    compares and commits a set's files itself and runs no hooks, so
    remove it and the `.gitattributes` line that uses it (your own Git
    still runs the hooks in `.git/hooks`).
  - Certificate and sign-in settings (`http.ssl*`, `http.emptyAuth`):
    the app signs in to GitHub itself, so remove them.
  Settings that run nothing (`http.postBuffer`, `url.*.insteadOf`,
  `pull.rebase`, `protocol.version`) are fine.
- A set folder another account on this computer owns (copied over, or
  on a share that records another owner) opens and syncs as any other:
  Git refuses a repository like that when it finds it by itself
  ("detected dubious ownership"), but the app always names the
  repository, and what its settings could do is what the app refuses
  above.

### The README

The README a share writes is generated from one template,
`crates/sync/src/readme.md` (`sync::readme`): the title "*Set name*
(*CODE*)" from `set.toml`, then installing the app (the newest release's
downloads, the same links as the app's own README; a test checks they
match), opening it from GitHub (the repository's `owner/name`), the manual
way (its clone address), working together, what's in the folder and
printing. A new set that isn't shared has none.

The generated part sits between `<!-- mtg-ai-set-creator:begin -->` and
`<!-- mtg-ai-set-creator:end -->` (invisible on GitHub). Write what you
like above or below them: every sync brings only that part up to date
when the set's name or code or the repository changes (renaming the set
updates the title on the next sync), and commits it like any edit. Delete
the markers and the README is yours: the app leaves it alone. A deleted
README stays deleted; **GitHub ▸ Update README** (also in the palette)
writes one again, or brings the generated part up to date right away.

### Git

The app uses the `git` command (macOS has it once Apple's Command Line
Tools are installed: `xcode-select --install`; the app says so if it's
missing). It ignores your global and system Git config (no hooks, no
signing, no credential helpers) and what a repository's own could run
([above](#what-the-app-wont-use)), and, over https only, sends the token to github.com as an
`Authorization` header in the environment, never in the repository's
config or a command line. Your own `git` uses your own credentials
(`gh auth login`, the Keychain helper) as usual. A transfer that stalls
(nothing for five minutes: `http.lowSpeedLimit=1`,
`http.lowSpeedTime=300`) is given up on and the sync counts as offline;
one that keeps moving, however big, has no time limit. No less than
that: while GitHub takes in a big push it sends only keepalives, which
curl mostly counts as nothing.

### How a sync works

`sync::engine::sync` (`crates/sync`):

1. Commit what changed ("Edit card/x.toml").
2. `git fetch origin main`. A repository just made (shared, duplicated)
   has no `main` yet, and fetching one it hasn't can hang git for good
   against GitHub, so until a fetch or push has left `origin/main` here
   the sync asks first (`git ls-remote origin refs/heads/main`) and
   skips the fetch when there is none.
3. Bring their commits in **by a merge, never a rebase** (nothing already
   shared is rewritten, and a conflict is settled once):
   - only they changed things: a fast-forward;
   - both did: a merge made in memory with `git merge-tree`, so the files
     on disk only change once the merge is whole. Files both changed are
     merged **field by field** if they are TOML (`sync::merge`: fields
     compared by value; tables key by key; arrays of tables like
     `[[faces]]` element by element when both have as many; other arrays
     whole; the merged file is yours with their fields put in, so
     comments and layout stay); what can't merge by itself waits in
     `.mtg/sync/merge.json` for the Resolve page (below).
4. `git push origin HEAD:main`; if someone pushed meanwhile, fetch, merge
   and push again. A push refused for want of write access ends as
   `Outcome::ReadOnly` (what came in stays in); while the set is known to
   be read-only, `sync_with(…, push: false)` skips this step.

The merge commit is "Merge changes from Anna", with your commit and
theirs as parents.

**Files waiting for a person** (`sync::held`): the merge doesn't wait for
them. It goes ahead, and is pushed, with **their** version of each such
file, so GitHub (and everyone who pulls) keeps theirs, never a
half-merged file nor yours unsettled. In the folder each keeps **your**
version, listed in `.mtg/sync/held`, which the history leaves out of
every commit (`card::history::HELD`), so it can't go up by accident.
`merge.json` keeps each file's base, mine and theirs blobs for the page;
each sync refreshes "theirs" from `HEAD` (their newer changes come in as
for any file) and "mine" from the folder. **Finish and Sync** writes the
chosen versions into the folder and commits them on top ("Settle changes
from Anna in card/x.toml"), then syncs. A waiting merge saved by an older
version of the app (which held everything back) is made again this way
on the next sync, its choices kept.

Before anything, a sync looks for a `git merge` or `git rebase` left
half-done by hand (`MERGE_HEAD`, `rebase-merge`, `rebase-apply`;
`sync::unfinished`): the app's own merges are made in memory and never
leave one. While there is one it doesn't sync (`Outcome::Unfinished`)
and the history doesn't commit.

### Deck collections

A collection's folder in the Play library (`play/collections/<collection>/`) is to
`crates/sync` what a set's folder is: its repository, `.gitignore`,
`.mtg/sync/`, README and commits are made by the same code, with the same
protections ([above](#what-the-app-wont-use)). What tells them apart is the
file at the top (`sync::kind`): it picks the README's template
(`readme-format.md`), what the texts call it, the repository's description
(which marks invitations) and where one from GitHub goes. A download goes
to the library's `.mtg/incoming/` first and becomes a collection only once
whole (`card::play::Library::take_in`). Stop Sharing
(`sync::setup::stop_sharing`) moves `.git` back to `.mtg/history.git`,
downloading the old versions a partial clone left on GitHub first.

### Merging with your own tools

While a file waits, yours is the file in the folder and theirs is in
`HEAD` (`git show HEAD:card/x.toml`; **Open in Terminal** on the Resolve
page). Edit the file to what you want with any tool, then choose **Keep
Mine** (**Keep All Mine** for a card): it keeps the file as you left it.

You can also push and pull from a terminal at any time; the app takes in
what it finds. If a `git merge`, `git pull` or `git rebase` stops
half-way (a conflict, an editor left open) and isn't finished, the app
doesn't sync or save versions until it is: the status bar says **⚠ A git
merge in this folder isn't finished** (or rebase), and its click
explains, with **I've Finished It** (finish it where it started, e.g.
`git commit` or `git rebase --continue`, then click: the app looks again
and syncs) and **Abort That Merge** (after a confirmation, `git merge
--abort` or `git rebase --abort`: the files go back as they were before
it began).

### Where the code is

- `crates/sync` (no GPUI, tested with a local bare repository standing in
  for GitHub): `git.rs` (running git, the auth header), `setup.rs`
  (sharing, cloning, the `.gitignore`, a GitHub copy turned on, a
  duplicate shared, sharing stopped), `kind.rs` (a set or a collection), `engine.rs` (syncing, merging,
  finishing a merge), `app_dir.rs` (`.mtg/` left out of what comes in,
  and no longer tracked by older clones), `links.rs` (links that came as
  text files, told), `force.rs` (Force Sync: counting each side's
  changes, settling every file with one side), `held.rs` (the files held back while they wait),
  `unfinished.rs` (a merge or rebase left half-done by hand), `merge.rs` (the TOML field merge), `conflict.rs`
  (what to ask, how to say it, "Keep Both" naming), `ai.rs` (the AI merge
  request and its checks), `github.rs` (the API through `curl`: device
  flow, repositories, GraphQL listing, collaborators, invitations).
- `crates/card`: `git.rs` (every git command line, what it pins),
  `git_settings_reviewed.tsv` (each of Git's settings that could run
  something, and what the app does about it),
  `git_safety.rs` (the app's own history made its own again, a shared
  set's repository checked before use), `app_dir.rs` (`.mtg/`: its
  names, no links in it), `history.rs`.
- `crates/app/src/github/`: the account, the dialog (sign in, share,
  open, invite), the Resolve page and the AI merge request;
  `workspace/github.rs` and `workspace/sync_run.rs`: the commands, when
  syncs run, the status bar's cloud; `workspace/sync_roots.rs`: which
  folder they work on (the set, or each collection of Constructed); `workspace/sync_notice.rs`: the
  waiting-conflict banner and status words, the unfinished-merge buttons;
  `workspace/force_sync.rs`: Force Sync's confirmation;
  `workspace/sync_copy.rs`: a GitHub copy's banner and Turn On Syncing;
  `workspace/duplicate_set.rs` and `set_dialog/`: Duplicate Set… (the
  copy itself is `card::duplicate`).

### Testing it with two people on one Mac

Two clones of a local bare repository stand in for GitHub (no account
needed: the token is only used for github.com):

```bash
git init --bare /tmp/remote.git
cp -R examples/sample-set /tmp/fredrik && cd /tmp/fredrik
git init -b main && git config mtg.sync true
git config user.name Fredrik && git config user.email f@example.com
git remote add origin /tmp/remote.git
git add -A && git commit -m "Share" && git push -u origin main
git clone /tmp/remote.git /tmp/anna && cd /tmp/anna
git config mtg.sync true && git config user.name Anna && git config user.email a@example.com
```

Open each folder in its own window (File ▸ Open Set Folder…), change the
same card's rules text differently in both, and wait (or click the
cloud): the second to sync gets the Resolve page.
`cargo test -p sync` runs the same story without a window.
