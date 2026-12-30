# Layout

Where each part is, a line a file.

```
Cargo.toml                 the workspace and the one version; the zed revision is pinned in Cargo.lock
crates/kotoba-core/        everything without a window
  src/dictate.rs             the speech models, downloads, the microphone, transcription, terms, taps, history
  src/sound.rs               a dictation's recording: written and read as AAC, and its levels
  src/clean.rs               post-processing: the small models, the prompt, `accept`
  src/told.rs                the preferences, terms and words to avoid as files in one folder: written whole, watched, import, export
  src/merge.rs               Onyx's: a file changed on the disk and in the window at once, joined
  src/control.rs             what was said turned into steps: the prompt, `plan`, the steps a line may be
  src/config.rs paths.rs     ~/.alkaline/kotoba/config.json and the folders under it, moved from ~/.kotoba at the first launch; each value read by itself
  src/update.rs              the newest release, its installer, and putting it in place
  src/bin/kotoba-core.rs     dictate models | download [key] | file <wav>; clean <key> <words|file>; control <key> <words|file> [app]; update
  native/llm.cpp build.rs    libllama on transcribe.cpp's ggml
  tests/core.rs
crates/kotoba-app/         the window
  src/main.rs                the app, its key bindings, its menus and the menu bar item's
  src/kotoba.rs              the app's one `Kotoba`: dictation, downloads, the key, permissions, updates
  src/settings.rs            the settings window: General, Dictation, Control, Models, About; the words' sheet, what every sheet is laid in
  src/writes.rs              the recordings being written down, and which of them Escape is for
  src/history.rs             dictation's history on its sheet: the rows, the voice at its foot, the search, a delete and its undo
  src/player.rs              a recording played, on a thread of its own
  src/controls.rs            the lists that drop down, and the keyboard along them
  src/browser.rs             the file browser, with what is Kotoba's of it
  src/scroll.rs              the wheel's router: a gesture stays in the scroller it began in (the template's)
  src/ambient.rs             the clock for what moves by itself (the template's)
  src/widgets.rs             the shared drawing: buttons, keys on caps, hover labels; what lights, comes, goes and slides; same_room, round_corners
  src/pill.rs                the pill at the top of the screen
  src/act.rs                 control's hands: apps, keys, the pointer, what the screen shows
  src/agent.rs               the person's agent, run with Kotoba's tools alone
  src/glow.rs                the frame round the screen while control works
  src/sys.rs                 the Mac's side: menu bar item, event tap, paste, sounds, permissions, screens
  src/i18n.rs                the window's words in the person's language
  src/licenses.rs            the notices of what the app is made with (assets/licenses.txt), opened from About
  src/look.rs                the appearance and the accent
  src/fonts.rs               the faces carried
  src/assets.rs              the pictures built in, then the studio's icons, then the toolkit's own
  assets/ themes/ locales/   the menu bar's leaf and the makers' marks, fonts, sounds, the app icon; the palette; the words
  macos/                     the Info.plist additions, the entitlements, the microphone's question in each language
crates/icons/              the studio's icons, the same in every product, with the scripts that draw them
crates/file-browser/       the studio's file browser, the same in every product
crates/settings-panel/     what the settings are built from, the same in every product: the sizes, a group, a row, a list's field, the plan of the sections
vendor/gpui/               gpui and its Mac backend, with what the studio changed (UPSTREAM.md)
vendor/gpui-component/     the vendored toolkit, with its UPSTREAM.md
vendor/llama.cpp/          libllama's sources, with its UPSTREAM.md
scripts/                   dev-app.sh, relaunch.sh, press-diff.R, corners.R, film.R and languages.R (looking at the window), make-icon.sh, make-readme-gif.sh and readme/, release-*.sh, vm-clean.R (the virtual machines emptied after a release), licenses.R and licenses/ (the notices of all that is linked in), dictate-sounds.py, control-sounds.R, speech-bench.R, records.R (records/)
docs/                      how each part works and its traps; release.md, how to cut a release; attribution.md, the code and ideas taken from others; probing.md; optimize.md, the optimization passes
records/                   what every optimization pass timed, looked at and left, a row a thing (optimize.csv), read and written with scripts/records.R
CHANGELOG.md               one section per release; the release job reads it
```
