# Principles

What the product stands on, the bar every change meets, and the rules that hold in every session, each with why. `AGENTS.md` names them in a line each; this is where they are whole.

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
- **The preferences and lists are kept as Onyx keeps a note**: written whole through a temp file and a rename (`told::write`), the preferences two seconds after the first change and when the window is left, on a thread of their own, and a change on the disk joined with what was typed (`merge::merge`), also one not read yet as a write starts (`told::save_preferences_over`), never written over. (`docs/dictation.md`, Kept as files)
- **A speech model is never handed a recording with no voice** (`speech_span`), and a recording of exact zeros is the system refusing the microphone: the settings open where it is allowed. (`docs/dictation.md`)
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
- **One copy of gpui.** It is 0.3.0 from crates.io, with what the studio changed in `vendor/gpui/` patched in by the root's `[patch.crates-io]`; every manifest says `gpui = "0.3.0"`, and another version or a git source makes a second copy nothing is built against. Changes go in `vendor/gpui/` or `vendor/gpui-component/`, marked `(Studio addition.)`, listed in the folder's `UPSTREAM.md` and taken back to the standards, whose copies these are, byte for byte. Rust is the version in `rust-toolchain.toml`. Build from the root, never inside `vendor/`. (`docs/platform.md`)
- **macOS alone.** Nothing is gated for or built for Windows or Linux; the code calls AppKit, Core Audio and Metal directly. (`docs/platform.md`)
- **Nothing personal is in the repository**: no signing identity, no credential, no path under one person's home. Scripts find them in the keychain or the environment.
