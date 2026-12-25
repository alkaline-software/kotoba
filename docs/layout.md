# Layout

Where each part is, a line a file.

```
Cargo.toml                 the workspace and the one version; the zed revision is pinned in Cargo.lock
crates/kotoba-core/        everything without a window
  src/dictate.rs             the speech models, downloads, the microphone, transcription, terms, taps, history
  src/clean.rs               post-processing: the small models, the prompt, `accept`
  src/told.rs                the preferences, terms and words to avoid as files in one folder: written whole, watched, import, export
  src/merge.rs               Onyx's: a file changed on the disk and in the window at once, joined
  src/control.rs             what was said turned into steps: the prompt, `plan`, the steps a line may be
  src/config.rs paths.rs     ~/.alkaline/kotoba/config.json and the folders under it, moved from ~/.kotoba at the first launch
  src/update.rs              the newest release, its installer, and putting it in place
  src/bin/kotoba-core.rs     dictate models | download [key] | file <wav>; clean <key> <words|file>; control <key> <words|file> [app]; update
  native/llm.cpp build.rs    libllama on transcribe.cpp's ggml
  tests/core.rs
crates/kotoba-app/         the window
  src/main.rs                the app, its key bindings, the menu bar item's choices
  src/kotoba.rs              the app's one `Kotoba`: dictation, downloads, the key, permissions, updates
  src/settings.rs            the settings window: General, Dictation, Control, Models, About; the sheets
  src/controls.rs            switches, choices that slide, lists that drop down, what comes and goes
  src/scroll.rs              a gesture stays in the scroller it began in
  src/widgets.rs             the shared drawing: buttons, keys on caps, hover labels, the motion's lengths, same_room, round_corners
  src/pill.rs                the pill at the top of the screen
  src/act.rs                 control's hands: apps, keys, the pointer, what the screen shows
  src/agent.rs               the person's agent, run with Kotoba's tools alone
  src/glow.rs                the frame round the screen while control works
  src/sys.rs                 the Mac's side: menu bar item, event tap, paste, sounds, permissions, screens
  src/i18n.rs                the window's words in the person's language
  src/licenses.rs            the notices of what the app is made with (assets/licenses.txt), opened from About
  src/look.rs                the appearance and the accent
  src/fonts.rs               the faces carried
  src/assets.rs              the icons and pictures built in, before the toolkit's own
  assets/ themes/ locales/   icons, fonts, sounds, the app icon; the palette; the words
  macos/                     the Info.plist additions, the entitlements, the microphone's question in each language
vendor/gpui-component/     the vendored toolkit, with its UPSTREAM.md
vendor/llama.cpp/          libllama's sources, with its UPSTREAM.md
scripts/                   dev-app.sh, relaunch.sh, press-diff.R, corners.R, make-icon.sh, make-readme-gif.sh and readme/, release-*.sh, licenses.R and licenses/ (the notices of all that is linked in), dictate-sounds.py, control-sounds.R, speech-bench.R
docs/                      how each part works and its traps; release.md, how to cut a release; attribution.md, the code and ideas taken from others; probing.md; optimize.md, the optimization passes and their log
CHANGELOG.md               one section per release; the release job reads it
```
