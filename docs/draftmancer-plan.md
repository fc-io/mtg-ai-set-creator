# Plan: draft a custom set online and play it in Cockatrice

**Proposed, not implemented.** Design in Card Set Creator, draft with friends
in [Draftmancer](https://draftmancer.com/), then play the drafted decks in
[Cockatrice](https://github.com/Cockatrice/Cockatrice/wiki/Custom-Cards-%26-Sets).
The host needs Card Set Creator. Players need a browser and Cockatrice,
not the project files, a GitHub account or an AI subscription.

## Decision before implementation

**Start with a local export folder and an HTTPS image address.** Offer two
short guides: Cloudflare Pages for drag and drop, GitHub Pages for people
already using GitHub. Both use the same files. No provider account in the
app, no automatic uploads and no change to how a set syncs.

Decide whether public images are acceptable for the first version. If
unreleased art must expire after a playtest, prioritise signed links instead.
That changes the export: each image needs its own URL and expiry, not just
a shared base address. Decide separately whether to automate publishing.

### Image hosting options

- **[GitHub Pages](https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits) — best for an existing GitHub user.**
  Publish just the rendered faces in a **separate** Pages repository.
  Stable addresses, familiar updates and no extra host to learn. GitHub
  Free supports public repositories. A published site is limited to 1 GB,
  with a soft 100 GB/month bandwidth limit. Old images can remain in Git
  history. [Pages deployment](https://docs.github.com/en/pages/getting-started-with-github-pages/configuring-a-publishing-source-for-your-github-pages-site)
  takes setup and time. Never make the private [set repository](github.md)
  public, put a GitHub token in an image URL or treat sync as publishing.
- **[Cloudflare Pages Direct Upload](https://developers.cloudflare.com/pages/get-started/direct-upload/) — easiest first draft.**
  Drag the image folder onto the dashboard and copy the `pages.dev` URL.
  No Git or domain required. [Static requests are free](https://developers.cloudflare.com/pages/functions/pricing/).
  Images are public. Dashboard uploads allow 1,000 files, 25 MiB each.
  Re-upload the complete site, including any old versions still in use,
  or give each draft its own deployment URL.
- **An existing HTTPS site — best if you already host files.**
  Copy the folder to a web server or object store and paste its address.
  Choose your own domain and retention policy. You manage availability,
  bandwidth, certificates and permission to load images from other sites.
  A login page or a link to a gallery is not a direct image URL.
- **[Private Cloudflare R2](https://developers.cloudflare.com/r2/api/s3/presigned-urls/) or [Amazon S3](https://docs.aws.amazon.com/AmazonS3/latest/userguide/using-presigned-url.html) — best for time-limited playtests.**
  Give each image a signed read link. Anyone with the link can fetch it
  until expiry, including anyone with a copy of the draft log or XML.
  R2 allows up to seven days. [R2 Standard](https://developers.cloudflare.com/r2/pricing/)
  includes 10 GB-month of free storage per month and no egress fees;
  storage and operations above allowances can cost money. Requires a
  bucket, a signing step and renewed files for a later draft. Expiry
  cannot erase downloaded images. It is not player authentication.

**How much space?** At an illustrative 0.6 MB per rendered face, 300 faces
take 180 MB. Eight players loading every face once would transfer about
1.44 GB before caching. Count backs and retained versions too. Show the
actual file count, largest file and total bytes before publication. Provider
limits checked 16 December 2026; recheck before shipping.

**Why not just attach the images?** A local `file://` path only works on
the designer's computer. Draftmancer accepts [image URLs](https://draftmancer.com/cubeformat.html);
embedding a set's PNGs would far exceed its [10 MB message limit](https://github.com/Senryoku/Draftmancer/blob/2c5e5ba865e9d1ef16b2eae78a940f548ad86fa8/src/server.ts#L85).
A local preview is useful, but do not promise an illustrated online draft
without reachable images.

## What the host and players do

1. **Prepare.** Choose **Export to Draftmancer** (proposed), a language and
   either a cube or a [generated booster batch](print-runs.md). For eight
   players drafting three packs each, check for 24 complete packs. Show
   missing art, stale runs, duplicate names and unsupported cards before
   rendering. Never regenerate a saved batch without asking.
2. **Publish images only.** Review the rendered fronts and backs, upload
   only the `publish/` folder to the chosen host and paste its HTTPS
   address. Check the images without login. Keep separate **Prepare**
   and **Finish** steps so a first-time host can get the URL after uploading.
3. **Start the draft.** In Draftmancer load `cards.txt` as the **Custom
   Card List** first. For a cube, choose pack size and let Draftmancer deal.
   For an exact batch, paste `packs.txt` into **Upload Boosters** next.
   Match the player and pack counts and leave pack shuffling off. Invite
   the players. Keep the pack list with the host to avoid spoilers.
4. **Play.** Give every player the same numbered XML file. In Cockatrice
   open **Card Database → Open custom sets folder**, put the XML there
   and reload the database. After deck building, use Draftmancer’s
   [Card Names export](https://github.com/Senryoku/Draftmancer/blob/2c5e5ba865e9d1ef16b2eae78a940f548ad86fa8/client/src/components/ExportDropdown.vue#L18)
   and load the list into Cockatrice. Check the main deck, lands and
   sideboard before joining a match. The XML supplies card definitions,
   not each player's picks. Test this handoff before publishing the guide.

## One export, three audiences

Prepare a new version under `export/draftmancer/<version>/`. Never upload
the parent folder. Keep previous versions usable until the host retires them.

| File or folder | Who needs it | Contents |
| --- | --- | --- |
| `publish/<version>/` | Image host | Only selected rendered faces, with unique filenames based on their content. |
| `host/cards.txt` | Draft organiser | UTF-8 Draftmancer list: `[CustomCards]` JSON first, then settings and draftable sheets. |
| `host/packs.txt` | Draft organiser | Exact mode only: one pick per line, blank line between packs. |
| `players/01-SET.xml` | Each player | Cockatrice v4 custom database with the same names and HTTPS `picurl` values. |
| `players/README.txt` | Each player | Set version, installation, deck import, sideboard and image troubleshooting. |
| `manifest.json` | Local app only | Version, IDs, face hashes, counts and warnings. No secrets or signed links. |

The image host sees the faces; Draftmancer receives the submitted card data
and packs. Neither needs the set folder, editing history, original art,
prompts, lore or credentials. A hidden URL is not access control. Review
rights before sharing. Block placeholder renders that expose art prompts.
Do not collect analytics or publish anything on save, sync or export.

## Implementation order

1. **Prove the handoff first.** Use a disposable, original mini-set and
   two seats. Verify both custom cards and exact packs in one session,
   then load both decks in clean Cockatrice profiles. Test sideboards,
   double-faced cards, split names and basic lands. If plain Card Names
   loses a name or sideboard boundary, provide a small local deck-list
   conversion step. Do not promise one-click play or require an API key.
2. **Build a deterministic exporter.** Keep format mapping in a GPUI-free
   Rust module with tests. Use one snapshot of the set, its shown language,
   card IDs and template for both outputs. Map name, set code, collector
   number, mana symbols, type, subtypes, colours, rarity, rules, stats,
   loyalty, backs and optional bot ratings to the [custom card format](https://draftmancer.com/cubeformat.html).
   Use one draftable entry per physical card, not per face. Keep tokens
   available for play but out of packs unless explicitly selected.
   Detect ambiguous names, including clashes with real cards. Use the same
   unambiguous names in both tools or stop with the affected cards listed.
3. **Preserve packs.** Support simple cubes and exact batches first.
   Reuse `card::print_run`'s saved groups, not a second collation engine.
   Check source hashes, equal pack sizes, quantities, extras and shortfalls.
   Use [Draftmancer's custom-card lookup](https://github.com/Senryoku/Draftmancer/blob/2c5e5ba865e9d1ef16b2eae78a940f548ad86fa8/src/Session.ts#L516-L560)
   with unambiguous identifiers. [Pack count must match](https://github.com/Senryoku/Draftmancer/blob/2c5e5ba865e9d1ef16b2eae78a940f548ad86fa8/src/Session.ts#L724-L735).
   Later, offer reusable weighted layouts for fresh drafts. Draftmancer’s
   `printRun` can start randomly and wrap around; it is not equivalent to
   our finite print runs. Never silently substitute it for an exact batch.
4. **Render once, use twice.** Reuse `card_render` and the face handling in
   `crates/app/src/render.rs`. Map each face to its URL and pass that map
   to `card::cockatrice::to_xml` instead of rewriting local paths in XML.
   Preserve [existing local exports](development.md#exporting). Check URL
   escaping, image types and anonymous access. Report broken links by card,
   allow retry and finish from the checked snapshot. If the set changes,
   offer a new version. Explain Cockatrice’s [image cache](https://github.com/Cockatrice/Cockatrice/wiki/Custom-Cards-%26-Sets)
   when updating an installed set.
5. **Expose the same workflow in the app and CLI.** Prototype a local
   `export-draftmancer` command, then add the export dialog, progress,
   cancel, preview, copy links and open-folder actions. Keep files staged
   until each step succeeds. Only check remote URLs on request. For a
   later uploader, show destination, visibility, bytes and retention, ask
   before publishing, scope credentials to the destination and keep them
   in secure local storage. Never log signatures or sync credentials.
6. **Document and verify.** Add a short host and player walkthrough,
   update CLI and feature docs, and update the comparison only when
   supported. No built-in game engine, Draftmancer account integration or
   uploads to a project-controlled service are needed.

## Acceptance checks

- **Offline:** golden and parser tests for both files, XML escaping,
  Unicode and translated names, duplicate names, double faces, split and
  adventure cards, missing art, stale runs, cancellation and repeat exports.
  Use local fixtures, not a live service, in automated tests.
- **Real draft:** verify all 24 packs against the saved groups, including
  repeated copies, then draft on two separate machines with enough other
  players or bots. Check draft, deck and game images without the host's
  login. Verify no unknown cards, lost sideboards or accidental extra picks.
- **Recovery:** test a broken image, an expired link, a renamed card and
  an updated set while the old draft is active. Regenerate links without
  changing picks. Confirm that only approved images appear on the host.
- **Before shipping:** run the local build, workspace tests and formatting
  checks, inspect the UI and record which Draftmancer and Cockatrice
  versions were tested. These are future checks, not a claim of live play.
