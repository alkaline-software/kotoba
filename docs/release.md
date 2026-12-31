# Releasing Kotoba

What to run, in order, to cut a release, and what to do when a step fails.

## What a release is

A `v*` tag names the commit, and everything on the release is built, tested and published from the signer's Mac. Nothing waits for GitHub's runners, which are many times slower (a Mac runner has 3 cores and 7 GB). Kotoba is published for the Mac alone: `scripts/release-publish.sh` makes the GitHub Release as a draft, with the tag's section of `CHANGELOG.md` as its notes, attaches the two disk images under stable names and publishes it:

| asset | built by | signed |
|---|---|---|
| `Kotoba-mac-arm64.dmg`, `Kotoba-mac-x64.dmg` | the signer's Mac | Developer ID, notarized, stapled |

The names never change, so `releases/latest/download/<name>` links stay valid. Kotoba is for macOS alone: no release carries anything for Windows or Linux.

## One-time setup on a Mac

- Rust via rustup, plus `rustup target add x86_64-apple-darwin`.
- `cargo install cargo-packager --locked`.
- CMake (`brew install cmake`), for transcribe.cpp.
- Xcode or its command line tools (`codesign`, `hdiutil`, `notarytool`, `stapler`).
- A `Developer ID Application` certificate in the login keychain (`security find-identity -v -p codesigning` lists it); `KOTOBA_SIGN_IDENTITY` names one when there are several.
- The notarytool keychain profile `notarytool-profile` (`xcrun notarytool store-credentials notarytool-profile` once, with the Apple ID, an app-specific password and the team ID); `NOTARY_PROFILE` names another.
- `gh auth login` with write access to the repository.
- For the disk image's background: Python with Pillow (`uv run --with pillow …`) and LXGW WenKai Medium in `~/Library/Fonts`.
- For an agent to cut a release without stopping: the allow rules in `.claude/settings.local.json` (An agent cutting the release).

## An agent cutting the release

Claude Code's auto mode judges each command, and it may refuse one that changes something outside the Mac, a release made public above all: v0.1.4 stopped at step 6 for the person to run `scripts/release-publish.sh`. A command that matches an allow rule runs without that judgment. The rules are the person's to write, in `.claude/settings.local.json` in the checkout (git ignores it): auto mode refuses an agent that writes its own permissions.

```json
{
  "permissions": {
    "allow": [
      "Bash(scripts/release-check.sh *)",
      "Bash(scripts/release-mac.sh *)",
      "Bash(scripts/release-publish.sh *)",
      "Bash(scripts/release-clean.sh)",
      "Bash(git tag -a v*)",
      "Bash(git push origin refs/tags/v*)"
    ]
  }
}
```

The commands of Redoing a release are left out on purpose: they delete a published release and its tag, and the person allows them for one redo or runs them. Without a rule an agent asks the person to run the step with `!` in the prompt (`! scripts/release-publish.sh X.Y.Z`), which runs it in the session, and goes on from its output.

## Each release

### 1. Bump the version

`version = "X.Y.Z"` in the root `Cargo.toml`; both crates inherit it. A release is built with `--locked`, so refresh the lock and commit it with the rest:

```
cargo check -p kotoba-app
```

### 2. Write the changelog section

What is made and waits for this release is in the studio's list: `Rscript scripts/records.R todo kotoba`, run in `standards`, its rows marked `release`.

`## vX.Y.Z` at the top of `CHANGELOG.md`, for the person installing the app: a numbered list, a topic in bold and one sentence, small fixes under **Fixes**, ten items at most. `scripts/release-notes.sh X.Y.Z` prints what the release page will show.

When a dependency, a face or a set of icons came or went since the last release, `Rscript scripts/licenses.R` writes the notices again (`crates/kotoba-app/assets/licenses.txt`); step 3 stops where they are behind.

### 3. Check it before the tag

Commit the bump and the changelog, then:

```
caffeinate -d -t 14400 &             # the display stays on, so the screen stays unlocked
scripts/release-check.sh X.Y.Z
```

It holds the commit to everything the tag will be held to: the version, the changelog section, the notary credential, a lock that builds `--locked`, a clean tree, no tag of that name yet, the tests, and the app build. The notary credential is out of reach while the screen is locked (When something fails); an agent starts `caffeinate` as a background command of its own. Do not tag until the check says "ready to tag".

### 4. Push and tag

```
git push origin HEAD                 # the branch
git push origin HEAD:main
git tag -a vX.Y.Z -m "Kotoba vX.Y.Z"
git push origin refs/tags/vX.Y.Z
```

The tests that count are the ones step 3 ran on this commit: `release-publish.sh` refuses a tag on any other.

### 5. Build, sign and notarize the Mac images

From the tagged commit, both chips in one build: the last step of each runs on one core, so the two take the time of one. `release-publish.sh` refuses an image older than the tag's commit.

```
cargo build --release --locked -p kotoba-app --target aarch64-apple-darwin --target x86_64-apple-darwin
scripts/release-mac.sh --no-build --notarize --target aarch64-apple-darwin
scripts/release-mac.sh --no-build --notarize --target x86_64-apple-darwin
```

Each run ends with `built dist/Kotoba-mac-<arch>.dmg (X.Y.Z, <arch>, signed, notarized)`. Check each run's exit code and last line, not output piped through `tail`.

### 6. Put them on the release and publish it

```
scripts/release-publish.sh X.Y.Z
```

It refuses unless `release-check.sh` passed on the tag's commit and both images are notarized, stapled and newer than that commit; then it uploads them to a draft, holds each to the checksum GitHub has for it, and publishes the draft as the latest release. A draft is not out: `releases/latest`, which the app's update check follows, names only published releases. The release is not done until it prints "published with notarized Mac images".

### 7. Install the release build here

```
scripts/release-install.sh X.Y.Z
```

It puts the new bundle beside the old and in its place by a rename, never copied over it, since the installed app may be running and a copy over a running app's executable can end it. While the old one runs its files are kept, in `~/Library/Caches/Kotoba-replaced.noindex`, until the next install: with them deleted the system refuses every question about its windows, and nothing can move or read them (Mado, December 30, 2026).

The release (`com.pingfanhu.kotoba`) has its own entries in Privacy & Security, apart from the dev build's (`com.pingfanhu.kotoba.dev`); a later release signed with the same Developer ID keeps them.

### 8. Delete the compiled files

```
scripts/release-clean.sh
```

Every time, without being asked, once step 6 printed its line and the installed copy opens. It deletes `target/` (every build, and with it the dev build's bundle) and `dist/`, empties the virtual machines (`scripts/vm-clean.R`), fails if Spotlight finds a second `Kotoba.app`, and refuses while the installed copy is not a notarized release or `dist/` holds images of a version not yet published. When the dev build is running, it hands over to the installed copy once the turn is over (`scripts/relaunch.sh --installed`): say so in the reply. The next build starts from nothing and takes some minutes.

`vm-clean.R` empties VMPal's `Windows 11` and `Ubuntu 26`, whichever product left things there: the installers tried, the builds, the trash, the system's old updates and restore points, the machines' snapshots. The freed room goes back to the Mac. The system, the installed app and the build tools stay. A machine that has not run since it was last emptied is passed over, and one with another release's build in it is left to that release. Each is started, emptied and shut down in under a minute, or some minutes after Windows has updated itself, so `release-clean.sh` runs in the background.

Then what waited for the release is marked as out, in `standards`: `Rscript scripts/records.R todo --shipped kotoba`.

### 9. Go back to main

What was written after the tag (a lesson of this release, a document) is committed first, so `git status --short` prints nothing. Then:

```
branch=$(git branch --show-current)
git push origin HEAD
git switch main
git pull --ff-only
git merge "$branch"
git push origin main
```

`git status -sb` says `## main...origin/main` and nothing else. The next piece of work begins from there (`AGENTS.md`, Beginning and ending a piece of work).

## Redoing a release under the same tag

Delete the release and the tag on both sides, cancel a run still going (`gh run cancel <run-id>`), then repeat from step 3 with the new commit; the Mac images are rebuilt and published again:

```
gh release delete vX.Y.Z --yes --repo alkaline-software/kotoba
git tag -d vX.Y.Z
git push origin :refs/tags/vX.Y.Z
```

An agent's auto mode refuses these as destructive unless the person allowed them (`Bash(gh release delete v*)`, `Bash(git tag -d v*)`, `Bash(git push origin :refs/tags/v*)` in `.claude/settings.local.json`); otherwise the person runs them.

## Signing in CI

For a release with no signer's Mac at hand. With five repository secrets, `release.yml`, run by hand on the tag, signs and notarizes the Mac images itself, and the last step is `gh release edit vX.Y.Z --draft=false --latest`:

```
security export -k login.keychain-db -t identities -f pkcs12 -P "<passphrase>" -o /tmp/cert.p12
gh secret set MACOS_CERTIFICATE_P12 --repo alkaline-software/kotoba < <(base64 -i /tmp/cert.p12)
gh secret set MACOS_CERTIFICATE_PASSWORD --repo alkaline-software/kotoba --body "<passphrase>"
gh secret set APPLE_ID --repo alkaline-software/kotoba --body "<Apple ID email>"
gh secret set APPLE_APP_PASSWORD --repo alkaline-software/kotoba --body "<app-specific password>"
gh secret set APPLE_TEAM_ID --repo alkaline-software/kotoba --body "<team id>"
rm /tmp/cert.p12
```

## The disk image

`release-mac.sh` makes a read-write image, mounts it, and has Finder set the 660 by 420 window, the 128 pt icons at 165 and 495, and the background, then converts it to a compressed read-only image. Only Finder writes a `.DS_Store` Finder honors, so the layout is not generated offline; this works on the GitHub macOS runners too. The background is `scripts/dmg/background.png`, 1320 by 840 at 2x, drawn by `scripts/dmg/background.py` in the app's page color and its green ("Drag Kotoba to Applications" and an arrow). The PNG is committed; run the script only when the picture changes. The app icon and the menu bar image are in `docs/look.md`.

## When something fails

Every failure met while cutting a release gets a line here once it is solved, with what would have caught it, and the steps are changed so it is caught before the tag next time.

- **"API rate limit exceeded" from `gh`** (v0.2.0, with Emaki's release beside it): GitHub allows an account 5,000 requests an hour, shared by every tool signed in to it (`gh`, each agent's session, GitHub Desktop), and `gh run watch` asks every 3 seconds unless told otherwise, several requests each time, so two releases watched at once spent the hour and publishing was refused until it reset. Step 4 watches once a minute (`--interval 60`); keep to one watcher a run, and a loop of your own that asks GitHub waits a minute between asks too. `gh api rate_limit` says what is left and does not count against it.
- **Finder "AppleEvent timed out (-1712)"**: macOS asked whether the terminal may control Finder and nobody answered. Allow it (Privacy & Security, Automation) and run again, then check that both images are in `dist/`.
- **"No Keychain password item found for profile: notarytool-profile"** while the profile is in place: the screen is locked, and the profile's keychain opens only while it is unlocked. Keep the display on (step 3) and notarize while the person is at the Mac.
- **"src refspec vX.Y.Z matches more than one"**: a branch has the tag's name. Push the tag by its full name, `refs/tags/vX.Y.Z`, as step 4 does. Once the tag exists, Git calls such a branch `heads/vX.Y.Z`, and a Git app lists it as a second, unpublished branch. Name the branch `vX.Y.Z-<what it is>`.
- **"Cargo.toml says X but the tag is vY"**: fix `Cargo.toml`, commit, redo the tag.
- **"CHANGELOG.md has no section '## vX.Y.Z'"**: add it, commit, redo the tag.
- **`--locked` fails after a bump**: `Cargo.lock` was not refreshed. `cargo check -p kotoba-app`, commit the lock.
- **Notarization rejected**: `xcrun notarytool log <submission-id> --keychain-profile notarytool-profile`; look for a binary without the hardened runtime or an unsigned helper the packager added.
- **The Finder layout step fails**: the volume `Kotoba vX.Y.Z` was already mounted, or Finder had no session. The script detaches a stale volume first; `hdiutil info` shows what is mounted.
- **The Mac images on the release are ad-hoc signed**, or macOS says the app "cannot be opened" after an update: step 6 was skipped. Run `scripts/release-publish.sh X.Y.Z`. `spctl -a -vv /Applications/Kotoba.app` must say "Notarized Developer ID"; `Signature=adhoc` from `codesign -dv` is an image GitHub built.
- **A release left as a draft**: the app's update check finds nothing, since `releases/latest` names only published releases. Step 6 is the release.
- **Two Kotobas in Launchpad or Spotlight**: `mdfind "kMDItemFSName == 'Kotoba.app'"`; keep only `/Applications/Kotoba.app`. The dev bundle lives in `target/debug/dev.noindex/`, which Spotlight passes by, and step 8 removes the rest.
- **"Node.js NN is deprecated" on a run**: an action is a major version behind. `gh api repos/<owner>/<action>/releases/latest -q .tag_name` gives the current one; move `rust.yml` and `release.yml` together.
