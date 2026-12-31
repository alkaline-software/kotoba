# AGENTS.md

## What this is

**Kotoba** (言葉, "words") is a macOS menu bar app for dictation anywhere: press a shortcut in any app, speak, and the words are pasted where the cursor is. A speech model on this Mac writes down what was said, and a small language model, when post-processing is on, tidies it up while keeping to what was said. Nothing said leaves the machine.

It also controls the Mac by voice: another key, a sentence in any language, and the language model turns it into steps Kotoba carries out, with a frame round the screen while it does. What needs the screen read goes to the person's own Claude Code or Codex, when they turn one on: the one place anything said leaves the machine (`docs/control.md`).

It is Emaki's dictation moved into an app of its own (Emaki is at `../emaki`). Kotoba is an Alkaline Software product: Rust, GPUI (Zed's toolkit) with the vendored gpui-component, a core crate with no window and an app crate with the window. It stands on its own: it never reads Emaki's data folder, and the person downloads its models again.

This file is the map: what the product is, the rules in a line each, and which doc to read before touching what. The detail is in `docs/`, each rule's whole story in `docs/principles.md`.

## The standard

Kotoba's design is held to the level of Awwwards, the Webbys and the FWA: minimal, calm, intuitive, finished in every state (`docs/design.md`). Every change to the window meets it unasked.

- Nothing changes from one frame to the next. (`docs/window.md`)
- A press moves nothing.
- No sharp corners.
- Words are few.
- Look before saying it is done: at all the change shows, hides or moves, in both appearances, at each state a press leads to beside the state before it (`scripts/press-diff.R`), and at every rounded box's corners enlarged (`scripts/corners.R`, `docs/probing.md`).

(`docs/principles.md`, The standard, has each in full.)

## Rules that hold everywhere

- **The person first.** Someone opens, presses, scrolls or closes a thing expecting something, and the product does that. Before building, write the expectation in one sentence; what was done for a moment (a zoom, a find) is not remembered; a fault reported is an expectation broken, looked for everywhere. (`docs/principles.md`, The person first)
Each is here because breaking it lost data or brought back a fixed bug. The doc named after a rule has the full story.

- Control's model sees what was said, never the screen, and every step, the model's or an agent's, passes `control::step`. (`docs/control.md`)
- An agent is off unless the person chooses one, and Kotoba never touches its login. (`docs/control.md`)
- Models are let go before the process exits (`dictate::unload`, `clean::unload`, at quit in `main.rs` and in the CLI), or every quit ends in a crash. (`docs/dictation.md`)
- One ggml in the program. (`docs/platform.md`)
- No model ships with the app.
- The preferences and lists are kept as Onyx keeps a note: written whole (`told::write`) on a thread of their own (`on_told_thread`), and a change on the disk joined with what was typed (`merge::merge`), also one not read yet (`save_preferences_over`), never written over. (`docs/dictation.md`)
- A speech model is never handed a recording with no voice (`speech_span`), and one of exact zeros opens the settings only where the microphone's permission is not given. (`docs/dictation.md`)
- Post-processing is taken only when it keeps to what was said (`clean::accept`). (`docs/dictation.md`)
- Terms are spelled as saved by `spell`, before post-processing and again after, and handed to the speech model as vocabulary.
- Nothing on the main thread waits on a model or on a sound, except a model at quit. (`docs/dictation.md`)
- The event tap is active, at the session level, and keeps from the app in front only dictation's key and Escape while dictation listens or writes.
- The paste marks the pasteboard as transient and puts the old contents back after 600 ms, unless something else was copied meanwhile.
- The pill is a borderless non-activating panel that ignores the pointer.
- Escape stops a dictation while it listens or writes, with no chime, and more than ten seconds of speech go into the history all the same. (`docs/dictation.md`)
- The dictation's key always listens, while the last words are being written too, and each is written in the order it was spoken. (`docs/dictation.md`)
- A recording lives and dies with its entry in the history, and "Don't save" writes none. (`docs/dictation.md`, The history)
- Dictation never waits on a window. (`docs/window.md`)
- Permissions are asked by the person's press, never on a timer. (`docs/window.md`, Permissions)
- A click the window swallows goes through `swallow_click`, or the toolkit's text drag never ends.
- Every word a person sees goes through `i18n::t` (or `tf`, `count`) and is in `locales/words.json` in every language; `cargo test -p kotoba-app` fails otherwise. (`docs/window.md`, Languages)
- Every button is a pill with an icon (`widgets::choice_pill`, `widgets::small_pill`, `widgets::drop_pill`), and every key shown goes through `widgets::key_text`.
- Every scroller that goes up and down names itself to the router as it is drawn (`Scrollers::name`, `name_over`, `name_own` in `scroll.rs`), or a flick in it scrolls whatever the pointer reaches next. (`docs/window.md`, Scroll routing)
- Every icon is the studio's (`crates/icons`), or a mark carried in `assets/`; `cargo test -p kotoba-app` fails on one nothing carries. (`docs/look.md`)
- Nothing lights, comes or goes by gpui's `hover` styles or a clock of its own: `widgets.rs` has the one way for each, and a test reads the sources. (`docs/window.md`, Motion)
- What only comes once a day or after a wait is waited for by itself, never looked for on a turning clock. (`docs/dictation.md`, `docs/platform.md`)
- A copy with a home of its own leaves the person's keys, clipboard, microphone and speakers alone (`sys::apart`). (`docs/probing.md`)
- One copy of gpui. (`docs/platform.md`)
- macOS alone. (`docs/platform.md`)
- Nothing personal is in the repository: no signing identity, no credential, no path under one person's home.

(`docs/principles.md`, Rules that hold everywhere, has each in full.)

## Beginning and ending a piece of work

Work on the app begins on a new branch named for the version it will be, and ends on `main` once that version is out. The steps are the same in every product of the studio's: `docs/git.md` in the standards (`../standards/docs/git.md` where that repository is beside this one, else https://github.com/alkaline-software/standards/blob/main/docs/git.md). Read it before the first git command. In short:

- Where the person has not said whether they want a plan or the work begun, ask. A plan makes no branch.
- To begin: nothing uncommitted or unpushed is left on the branch at hand, `main` is switched to and level with GitHub (`git pull --ff-only`), and a new branch from it is pushed, `vX.Y.Z-<what it is about>`, one word or two in kebab case. A small version (小版本) adds one to the last number; a big one (大版本) adds one to the middle number and sets the last to 0.
- To end, after the release (`docs/release.md`, its last step): the branch is committed and pushed, merged into `main`, and `main` is switched to.

## Before you edit, read

| You are about to touch | Read first |
|---|---|
| `kotoba-core/src/dictate.rs`, `sound.rs`, `clean.rs`, `told.rs`, `native/llm.cpp`, `build.rs`; dictation in `kotoba-app/src/kotoba.rs`; `writes.rs`, `player.rs`, `pill.rs`; the tap, paste and sounds in `sys.rs` | `docs/dictation.md` |
| Anything a person sees: a page, a row, a control, a sheet, the menu | `docs/design.md` |
| `settings.rs`, `history.rs`, `controls.rs`, `scroll.rs`, `browser.rs`, `main.rs`, the window and permissions in `kotoba.rs`, the menu bar in `sys.rs` | `docs/window.md` |
| `look.rs`, `fonts.rs`, `assets.rs`, `widgets.rs`, `assets/`, `themes/`, `crates/icons` | `docs/look.md` |
| `vendor/`, `Cargo.toml`, `.github/workflows/`, scripts, `update.rs`, `config.rs`, `paths.rs` | `docs/platform.md` |
| `kotoba-core/src/control.rs`; `act.rs`, `agent.rs`, `glow.rs`; control in `kotoba.rs` | `docs/control.md` |
| Checking a change in the window from a script | `docs/probing.md` |
| Making Kotoba faster or lighter: a pass of optimization, its rules, its record | `docs/optimize.md` |
| Cutting a release | `docs/release.md` |
| Where a file is, what a script does | `docs/layout.md` |
| Running the dev build, relaunching, cleaning up after a release | `docs/running.md` |

Emaki's own docs (`../emaki/docs/composer.md`, `window.md`, `look.md`) hold the longer history of the parts that came from there.

## Layout

The tree of the repository, a line a file: `docs/layout.md`.

`crates/icons`, `crates/file-browser`, `crates/settings-panel` and `vendor/` are the studio's, the same byte for byte in every product, and `scroll.rs` and `ambient.rs` the standards' template's: a change goes back there (`Rscript scripts/shared.R ../kotoba`, run in `standards`, says where a copy differs).

## Running it

`docs/running.md` has the whole of it. In short:

- `cargo build -p kotoba-app && scripts/relaunch.sh` after a change to the app, as the last command; documents alone need no relaunch.
- One Kotoba at a time: a new one asks the other to quit. A probe copy has its own `KOTOBA_HOME` (`docs/probing.md`).
- A release ends with `scripts/release-clean.sh` (`docs/release.md`).

## Writing things down

- Each document has one job. This file: what Kotoba is, the rules every session follows, where to read next. `docs/<part>.md`: how one part works and why, with its traps. `docs/release.md`: how to cut a release. `CHANGELOG.md`: what each release changed for the person installing it. `docs/probing.md`: how to look at the window from a script. `docs/optimize.md`: how Kotoba is kept fast and light, and `records/optimize.csv` what every pass timed (`Rscript scripts/records.R optimize`). `README.md`: a short introduction for GitHub. Nothing else is kept as a file: a plan or a list of tasks goes stale within weeks.
- How a part works, a trap, or a fact learned about gpui or macOS goes in that part's file under `docs/`, in its `## Rules` when it must not be broken. This file gets a line only for a rule every session must follow, or a new row in the table above. That line is one sentence and the doc to read; the story goes in the doc (`docs/principles.md` for the rules). Codex reads at most 32 KB of instruction files and Claude Code reads this one at every session, so it stays short.
- Write what is so now and why. What was checked and how belongs in the reply to the person, not in a doc.
- Plain words, short declarative sentences, the reason after the rule. No hard wraps in Markdown: a paragraph or a list item is one line. American spelling. No em dashes. Name the place, not a line number.

## Testing

```
cargo test -p kotoba-core
cargo test -p kotoba-app       # the languages' table, the icons, the motion, the lists' keys
cargo build -p kotoba-app
```

Never run `cargo fmt`: the code is laid out with lines up to 200 wide and short bodies kept on one line, and rustfmt's defaults rewrite every file. `rustfmt --edition 2021 --config max_width=200,use_small_heuristics=Max <file>` comes closest, for new code only.

`tests/core.rs` points `KOTOBA_HOME` at a temp tree (`isolated()`); inherit that for anything touching disk. The suite must pass before committing, and `scripts/release-check.sh` runs it again before a tag.
