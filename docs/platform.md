# Platform

About `vendor/`, `Cargo.toml`, `Cargo.lock`, `.github/workflows/`, `scripts/`, `crates/kotoba-core/src/update.rs`, `config.rs`, `paths.rs`, and `crates/kotoba-app/src/sys.rs`.

## Rules

- **Kotoba is for macOS alone**, on Apple silicon and Intel. Nothing is gated for another system and nothing is built for one: the code calls AppKit, Core Audio and Metal directly. Windows and Linux builds were dropped in v0.1.4, and their installers taken off every earlier release.
- `vendor/llama.cpp` is built against transcribe-cpp's ggml and must come from the llama.cpp commit that ggml was synced from (`vendor/llama.cpp/UPSTREAM.md`). Update the two together.
- Build and test from the repository's root, never inside `vendor/gpui-component`: it is a workspace of its own, and cargo there resolves its own lock against another gpui.
- Never put another version of gpui, or a git source of it, in a manifest: gpui-component builds against gpui 0.3.0 from crates.io, and anything else makes a second copy of gpui it does not build against. What the studio changed in it is in `vendor/gpui/`, patched in by the root `Cargo.toml` (`vendor/gpui/UPSTREAM.md`, with how a newer one is taken).
- Every change under `vendor/gpui-component/` is marked in the source and listed in `vendor/gpui-component/UPSTREAM.md`. The copy is Emaki's, with Emaki's changes in it, marked `(Emaki addition.)`.
- Nothing personal is in the repository. `release-mac.sh` and `dev-app.sh` take the first Developer ID identity in the keychain, or `KOTOBA_SIGN_IDENTITY`; the notary credential is a keychain profile.
- The `.icns` is the full square, opaque to its corners: macOS 26 masks every app icon itself, and anything transparent shows as a gray border.
- Leave no second `Kotoba.app` where Spotlight indexes. The dev build's bundle is in a folder named `.noindex` for this.

## Data

`~/.alkaline/kotoba`, in the studio's folder beside its other apps' (`KOTOBA_HOME` overrides, as tests and probes do): `config.json` with every setting under `app`, `models/`, `writing/` (the preferences, terms and words to avoid, `told.rs`), `dictation/history.jsonl`, `state/update.json`, `state/ui.json` (what the file browser remembers), `agent/`, `cache/`. A `~/.kotoba` from before the move is moved there whole at the first launch (`paths::settle`): one rename, so the data is never half in each place, and a rename that fails leaves the old folder where it was and in use. A value of a file that this version cannot read is left at its default by itself (`paths::read_as`), so an update that changes one value's shape puts back no other choice. Nothing in the folder or outside it holds a path into it (the settings may hold a path out of it, to the person's own folder for the preferences and lists): models are found by name under `models/`, and the agent's folder is named at each run. Kotoba never reads Emaki's data folder.

## Building

Building needs CMake (`brew install cmake`) for transcribe.cpp, and the Intel target (`rustup target add x86_64-apple-darwin`) for the Intel image.

## CI and releases

`docs/release.md` is the procedure. `rust.yml` runs the tests, an app build and the CLI on a macOS runner at every push to `main` and every pull request; `release.yml` builds both disk images on a `v*` tag into a draft release. The notarized images are built on this machine (`scripts/release-mac.sh`) and uploaded over CI's (`scripts/release-publish.sh`).

## Self-update

`update.rs`: the newest version is the tag `releases/latest` redirects to, the disk image for the Mac's chip is fetched under its stable asset name, mounted, `Kotoba.app` copied beside the running bundle and swapped in, and the new app opened once this one has gone. The disk image is deleted once the install is over, whether it worked or not: each try fetches its own. `Kotoba::run_check` and `install_update_now` run it on threads; the daily check waits for its own hour when `app.check_updates` is on (`check_updates_when_due`: one wait until a day has passed since the last, looked at again as the Mac wakes, since a timer does not count the time it slept), and a newer version found puts a dot on the rail's About, where the updates are, and its name in the menu bar's menu. It is remembered (`state/update.json`), so it is there after a relaunch too. A daily check that cannot reach GitHub says so beside Updates for six seconds, as a pressed one does.

## The bundles

`scripts/dev-app.sh` starts the build as `target/debug/dev.noindex/Kotoba.app` (`com.pingfanhu.kotoba.dev`), opened through the system with a Dock launch's environment and signed with the developer's identity, so a permission given to it outlives a rebuild. The release is `com.pingfanhu.kotoba`: each is its own entry in Privacy & Security.
