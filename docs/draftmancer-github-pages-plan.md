# Plan: one-click Draftmancer export with GitHub Pages

**Proposal, not a shipped feature.** After a one-time setup, the organiser
clicks **Publish images & export**. Card Set Creator publishes only changed
card faces, checks that the images are live and writes the matching
Draftmancer and Cockatrice files. Players do not need a GitHub account.

This is the publishing step of the [online draft plan](draftmancer-plan.md).
That plan covers card mapping, exact boosters, the files each player needs
and how to play a match. The organiser still starts the Draftmancer session
and shares the Cockatrice XML. This feature does not create a room or
submit the set to Draftmancer.

## What the organiser sees

1. **First export:** choose **Export to Draftmancer → GitHub Pages**.
   Sign in with the [existing GitHub account](github.md#sign-in). Show a
   proposed new repository, for example `alex/river-draft-images`, separate
   from the design repository. Offer **Use my own HTTPS host** instead.
2. **Preview:** show the destination, fronts and backs, new and reused
   image counts, upload size and retained storage. Flag missing art and
   block any placeholder that would show a private art prompt.
3. **Confirm:** “Anyone can view or copy these card images, including the
   text printed on them. Your project files and history stay private.”
   On first use the button says **Create public image repository & publish**.
   Cancel before this step makes no remote changes.
4. **Next export:** remember the destination locally. Show the difference
   from the last publication and one explicit **Publish images & export**
   button. Ask for setup again if the account, destination or visibility
   changes. Never publish on edit, autosave, sync or app launch.
5. **Result:** show **Open Draftmancer**, **Show host files** and **Show
   player files**. Explain which file to upload first. For an exact draft,
   show the pack count and keep the pack list out of the player folder.

## How to publish safely

- **Prepare once.** Freeze the selected cards, art, language and booster
  batch. Render locally using the same renderer as the preview. From the
  approved `publish/` folder, build a list of regular image files and
  hashes. Reject symlinks, unexpected files and paths outside that folder.
  Never push the project tree, its Git history, original artwork, lore,
  prompts, deck lists, XML, pack lists, credentials or local manifest.
- **Set up a separate site.** Reuse the app's GitHub client and secure
  sign-in. [Create a public repository](https://docs.github.com/en/rest/repos/repos#create-a-repository-for-the-authenticated-user)
  owned by the organiser. If the name is taken, offer a new name. Never
  adopt an unrelated repository, change an existing repository's visibility
  or publish from the set's remote. Pin the new repository ID locally.
- **Deploy one batch.** Use a clean, independent image repository. Push
  one normal commit containing only the approved images and a generated
  `.nojekyll` marker. Once the branch exists, [enable Pages](https://docs.github.com/en/rest/pages/pages#create-a-github-pages-site)
  from its root and read GitHub's returned `html_url`. Use [branch
  publishing](https://docs.github.com/en/pages/getting-started-with-github-pages/configuring-a-publishing-source-for-your-github-pages-site),
  not a workflow in the app or set repository. GitHub runs its own Pages
  deployment. No custom workflow or repository secret is needed.
- **Reuse unchanged images.** Map local faces to `faces/<content-hash>.png`.
  Two versions can reference the same file. Changing one face adds one
  object, not another full set. Recheck the remote head before pushing;
  stop on unexpected changes, never force-push. Skip the commit and
  deployment entirely if all required images are already live.
- **Verify before finishing.** Wait for the intended deployment, not just
  a successful push. With bounded concurrency, fetch the required HTTPS
  images without GitHub credentials and verify the expected content.
  Check changed files against their hashes. Reuse verified results for
  unchanged files when the remote version matches. Write the same working
  URLs into Draftmancer and Cockatrice from the frozen snapshot. Replace
  the local output only after verification succeeds.

## Limits and recovery

- **Permissions:** the app's OAuth flow already asks for `repo`. A
  fine-grained token may need repository creation rights, Contents write,
  and Pages and Administration write for setup. Explain the missing
  permission and offer manual hosting rather than silently asking for
  broader access. If an organisation blocks public sites, respect that.
- **Capacity:** [GitHub Pages limits](https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits)
  include a 1 GB published site and soft limits of 100 GB per month and
  10 branch builds per hour. Count retained faces plus new unique bytes,
  warn at 80% and stop before exceeding the site limit. Keep a margin for
  site files. Offer manual hosting or a new destination, never automatic
  deletion. Old exports depend on their URLs. Removing an image from the
  site does not remove copies from Git history, caches or downloads.
- **Interrupted publication:** save the repository ID, commit and current
  step locally, not the token. If creation, push or verification times out,
  inspect the remote before retrying. [Publication can take up to ten
  minutes](https://docs.github.com/en/pages/getting-started-with-github-pages/creating-a-github-pages-site).
  Show **Waiting for Pages** and **Retry verification**. After a push,
  cancellation stops waiting; it cannot promise to retract public images.
  Preserve the previous working export and explain what is already public.

## Implementation and acceptance

1. **Local publisher first.** Define the input manifest and URL map without
   GPUI. Keep the manual HTTPS route working. Test identical, changed and
   duplicate faces, two-sided cards, path rejection and the storage budget.
2. **GitHub adapter.** Extend `crates/sync` using a separate publishing
   module, not the set merge engine. Test with a fake API, local bare Git
   remote and fake image responses. Cover missing permissions, name
   collision, stale deployments, rate limits, interrupted pushes and retry.
3. **App integration.** Add preview, explicit consent, progress and resume
   to the export dialog. Inspect screenshots and run the local build,
   workspace tests and formatting checks. No live uploads in automated tests.
4. **Opt-in rehearsal before release.** With explicit approval, use a
   disposable image site and original test cards. Verify from a signed-out
   second machine that both tools show the same art. Re-export unchanged:
   zero uploads. Edit one face: one new image, and the original draft still
   works. Complete a draft and load both decks in Cockatrice. Check the
   public tree contains only approved files before documenting support.
