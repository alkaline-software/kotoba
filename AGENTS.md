# AGENTS.md

## What this is

**Kotoba** (言葉, "words") is a macOS menu bar app for dictation anywhere: press a shortcut in any app, speak, and the words are pasted where the cursor is. A speech model on this Mac writes down what was said, and a small language model, when post-processing is on, tidies it up while keeping to what was said. Nothing said leaves the machine.

It also controls the Mac by voice: another key, a sentence in any language, and the language model turns it into steps Kotoba carries out, with a frame round the screen while it does. What needs the screen read goes to the person's own Claude Code or Codex, when they turn one on: the one place anything said leaves the machine (`docs/control.md`).

It is Emaki's dictation moved into an app of its own (Emaki is at `../emaki`). Kotoba is an Alkaline Software product: Rust, GPUI (Zed's toolkit) with the vendored gpui-component, a core crate with no window and an app crate with the window. It stands on its own: it never reads Emaki's data folder, and the person downloads its models again.

## The standard

Kotoba's design is held to the level of Awwwards, the Webbys and the FWA: minimal, calm, intuitive, finished in every state (`docs/design.md`). Every change to the window meets it unasked.

- **Nothing changes from one frame to the next.** What appears, goes, opens, closes, grows or moves does so over a moment. A jump is a bug. Use the pattern its neighbors use (`docs/window.md`, Motion).
- **A press moves nothing.** A press changes what is in its own place and nothing else: no row, card, sheet or page grows, shrinks or moves by a pixel, in any direction. What it has to say goes in room that is there in every state (the button's own words, beside the row's name on its line with `line_noted`, the line under the row's name, a mark in the row's empty room, the window's top for a notice, a tooltip for a reason); a note of what a press did fades after six seconds (`UPDATE_NOTE_FOR`), while one of something still going on stays; and a control whose words change is one width in every language (`PERMIT_W`, `UPDATE_W`, `MODEL_SLOT_W`, `COPY_W` in `settings.rs`; lines in `widgets::same_room`).
- **No sharp corners.** A rounded box is round at every corner whatever is drawn in it. gpui clips content to the rectangle, never the rounded corner, so a ground near a corner is rounded to the box's radius less its inset, a list on a sheet stops short of the sheet's foot, and a box whose content reaches a corner over an opaque ground lays `widgets::round_corners` last.
- **Words are few.** Say what to do once, to someone who can use a computer. No note that repeats what the control above it shows.
- **Look before saying it is done:** at all the change shows, hides or moves, in both appearances, at each state a press leads to beside the state before it (`scripts/press-diff.R`), and at every rounded box's corners enlarged (`scripts/corners.R`, `docs/probing.md`).

## Rules that hold everywhere

Each is here because breaking it lost data or brought back a fixed bug. The doc named after a rule has the full story.

- **Control's model sees what was said, never the screen,** and every step, the model's or an agent's, passes `control::step`: no shell, no script, no address but a web page. Enter stays the person's in a terminal. (`docs/control.md`)
- **An agent is off unless the person chooses one,** and Kotoba never touches its login: it runs the person's own install as published. (`docs/control.md`)
- **Models are let go before the process exits** (`dictate::unload`, `clean::unload`, at quit in `main.rs` and in the CLI), or every quit ends in a crash. (`docs/dictation.md`)
- **One ggml in the program.** libllama is compiled from `vendor/llama.cpp` against transcribe-cpp-sys's ggml headers. Never add a second copy; update the two together. (`docs/platform.md`)
- **No model ships with the app.** The person downloads each, checked by SHA-256.
- **Whisper is never handed a recording with no voice** (`speech_span`), and a recording of exact zeros is the system refusing the microphone: the settings open where it is allowed. (`docs/dictation.md`)
- **Post-processing is taken only when it keeps to what was said** (`clean::accept`). The person's preferences come first in the system turn; the examples stay. (`docs/dictation.md`)
- **Terms are spelled as saved** by `spell`, before post-processing and again after, and handed to the speech model as vocabulary. **Words to avoid are left out** by `avoid`, at the same two places.
- **Nothing on the main thread waits on a model or on a sound, except a model at quit.** The tap is on the main thread, so a wait there holds every key and click on the Mac, in every app. A model's lock is held for as long as it loads or writes: whatever takes one runs off the main thread (`release_idle`, `remove`). A chime waits for the sound output to wake (`sys::play_sound`). (`docs/dictation.md`)
- **The event tap is active, at the session level,** and keeps from the app in front only dictation's key and Escape while dictation listens or writes. It skips events while Kotoba is in front, where the local monitor sees them.
- **The paste marks the pasteboard as transient** and puts the old contents back after 600 ms, unless something else was copied meanwhile.
- **The pill is a borderless non-activating panel** that ignores the pointer. The notch layout has not been seen on a notched screen yet.
- **Escape stops a dictation** while it listens or writes, with no chime: nothing is pasted or kept, and the models stop where they can (`cancel_dictation`, `dictate::Stop`). The dictation's key does nothing while the words are being written. (`docs/dictation.md`)
- **Dictation never waits on a window.** The settings window comes and goes; `Kotoba` outlives it, and its work runs on the app's clock (`cx.spawn`, never `spawn_in` a window). (`docs/window.md`)
- **Permissions are asked by the person's press, never on a timer.** Accessibility is watched (`trust_changes`) and the tap starts the moment it is given; whether it is given is whether the tap can be made, never `AXIsProcessTrusted`, which a running process reads once. A new tap is tried only after Allow or while `AXIsProcessTrusted` says yes: a tap made unasked has the system ask. (`docs/window.md`, Permissions)
- **A click the window swallows goes through `swallow_click`,** or the toolkit's text drag never ends.
- **Every word a person sees goes through `i18n::t`** (or `tf`, `count`) and is in `locales/words.json` in every language; `cargo test -p kotoba-app` fails otherwise. (`docs/window.md`, Languages)
- **Every button is a pill with an icon** (`widgets::choice_pill`, `widgets::small_pill`), and every key shown goes through `widgets::key_text`.
- **Every scroller that goes up and down names itself** to the router as it is drawn (`inner_scroller`, `kept_scroll` in `scroll.rs`), or a flick in it scrolls whatever the pointer reaches next. (`docs/window.md`, Scroll routing)
- **Every picture the code names is carried** in `assets/`; `cargo test -p kotoba-app` fails otherwise. (`docs/look.md`)
- **One copy of gpui.** The pin is in `Cargo.lock`, not a `rev` of our own. Changes to the toolkit go in `vendor/gpui-component/`, marked and listed in its `UPSTREAM.md`. Build from the root, never inside `vendor/`. (`docs/platform.md`)
- **macOS alone.** Nothing is gated for or built for Windows or Linux; the code calls AppKit, Core Audio and Metal directly. (`docs/platform.md`)
- **Nothing personal is in the repository**: no signing identity, no credential, no path under one person's home. Scripts find them in the keychain or the environment.

## Before you edit, read

| You are about to touch | Read first |
|---|---|
| `kotoba-core/src/dictate.rs`, `clean.rs`, `native/llm.cpp`, `build.rs`; dictation in `kotoba-app/src/kotoba.rs`; `pill.rs`; the tap, paste and sounds in `sys.rs` | `docs/dictation.md` |
| Anything a person sees: a page, a row, a control, a sheet, the menu | `docs/design.md` |
| `settings.rs`, `controls.rs`, `scroll.rs`, `main.rs`, the window and permissions in `kotoba.rs`, the menu bar in `sys.rs` | `docs/window.md` |
| `look.rs`, `fonts.rs`, `assets.rs`, `widgets.rs`, `assets/`, `themes/` | `docs/look.md` |
| `vendor/`, `Cargo.toml`, `.github/workflows/`, scripts, `update.rs`, `config.rs`, `paths.rs` | `docs/platform.md` |
| `kotoba-core/src/control.rs`; `act.rs`, `agent.rs`, `glow.rs`; control in `kotoba.rs` | `docs/control.md` |
| Checking a change in the window from a script | `docs/probing.md` |
| Making Kotoba faster or lighter: a pass of optimization, its rules, its log | `docs/optimize.md` |
| Cutting a release | `docs/release.md` |

Emaki's own docs (`../emaki/docs/composer.md`, `window.md`, `look.md`) hold the longer history of the parts that came from there.

## Layout

```
Cargo.toml                 the workspace and the one version; the zed revision is pinned in Cargo.lock
crates/kotoba-core/        everything without a window
  src/dictate.rs             the speech models, downloads, the microphone, transcription, terms, taps, history
  src/clean.rs               post-processing: the small models, the prompt, `accept`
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
  src/look.rs                the appearance and the accent
  src/fonts.rs               the faces carried
  src/assets.rs              the icons and pictures built in, before the toolkit's own
  assets/ themes/ locales/   icons, fonts, sounds, the app icon; the palette; the words
  macos/                     the Info.plist additions, the entitlements, the microphone's question in each language
vendor/gpui-component/     the vendored toolkit, with its UPSTREAM.md
vendor/llama.cpp/          libllama's sources, with its UPSTREAM.md
scripts/                   dev-app.sh, relaunch.sh, press-diff.R, corners.R, make-icon.sh, make-readme-gif.sh and readme/, release-*.sh, dictate-sounds.py, control-sounds.R
docs/                      how each part works and its traps; release.md, how to cut a release; probing.md; optimize.md, the optimization passes and their log
CHANGELOG.md               one section per release; the release job reads it
```

## Running it

```
cargo build -p kotoba-app && scripts/relaunch.sh   # quit the running Kotoba, start the new build as an app
scripts/dev-app.sh                                 # start the build as target/debug/dev.noindex/Kotoba.app
```

On a Mac the build runs as a bundle (`com.pingfanhu.kotoba.dev`), signed with the developer's identity, so the microphone and Accessibility given to it outlive a rebuild. The release (`com.pingfanhu.kotoba`) is a separate entry in Privacy & Security, given on its own.

**One Kotoba at a time.** A Kotoba opened while another runs, the release or the build, asks the other to quit and makes it a few seconds on (`sys::end_other_kotobas`): two would each take dictation's key. A probe copy, with its own `KOTOBA_HOME`, ends none (`docs/probing.md`). After a change to the app, build it and run `scripts/relaunch.sh` as the last command. A change to documents alone needs no relaunch.

A release ends with nothing compiled left: `scripts/release-clean.sh` deletes `target/` and `dist/` (`docs/release.md`, step 8).

## Writing things down

- Each document has one job. This file: what Kotoba is, the rules every session follows, where to read next. `docs/<part>.md`: how one part works and why, with its traps. `docs/release.md`: how to cut a release. `CHANGELOG.md`: what each release changed for the person installing it. `docs/probing.md`: how to look at the window from a script. `docs/optimize.md`: how Kotoba is kept fast and light, with the log of every optimization pass. `README.md`: a short introduction for GitHub. Nothing else is kept as a file: a plan or a list of tasks goes stale within weeks.
- How a part works, a trap, or a fact learned about gpui or macOS goes in that part's file under `docs/`, in its `## Rules` when it must not be broken. This file gets a line only for a rule every session must follow, or a new row in the table above.
- Write what is so now and why. What was checked and how belongs in the reply to the person, not in a doc.
- Plain words, short declarative sentences, the reason after the rule. No hard wraps in Markdown: a paragraph or a list item is one line. American spelling. No em dashes. Name the place, not a line number.
- A release's branch is named `vX.Y.Z-<what it is>`, never the tag's own name (`docs/release.md`).

## Testing

```
cargo test -p kotoba-core
cargo test -p kotoba-app       # the languages' table, the pictures carried
cargo build -p kotoba-app
```

`tests/core.rs` points `KOTOBA_HOME` at a temp tree (`isolated()`); inherit that for anything touching disk. The suite must pass before committing, and `rust.yml` runs it on a macOS runner.
