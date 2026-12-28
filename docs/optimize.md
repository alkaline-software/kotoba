# Optimization

About keeping Kotoba fast and light: the three aims of a pass, how one is done, the rules passes have left, and the log that makes each pass start where the last one stopped. The studio's method is the standards' `docs/optimize.md`; this page is Kotoba's own part of it.

## Rules

- **A pass has three aims:** the best speed; the least use of the computer (CPU, memory, power, wakeups, disk, network, processes); and nothing Kotoba does lost. The third is never traded for the other two: a change that saves time and changes what a person sees, hears or can do, or a word a model writes, is not made.
- **Measured before and after,** the same way both times, with a stopwatch in a copy or a throwaway test, taken out when done. The numbers go in the log. The first guess is often wrong: a change that looked right saved nothing until it was timed.
- **Incremental.** A pass reads the log's last entry and looks only at what changed since the commit it names (`git diff <commit>..`), plus anything it left for later. With no entry, the pass covers everything. A pass that is not logged is lost to the next one.
- **Kotoba mostly waits.** It sits in the menu bar all day with its window closed, so what it costs at rest counts more than what it costs at work: no timer turns while nothing moves: a model unused and the day's look for an update each wait once, for their own time. What draws by a clock (the pill's bars) is an `ambient::live`, and stops when what it draws is gone. The toolkit's clocks count as ours: gpui-component's notification list ticked every 50 ms for as long as the window was open, with no notification ever shown (`vendor/gpui-component/UPSTREAM.md`).
- **The main thread never waits.** The event tap is on it, so a wait there holds every key and click on the Mac, in every app. A model's lock, a sound, an Accessibility call and a file go to a thread of their own (`docs/dictation.md`, `docs/control.md`).
- **Nothing slow is asked while a frame is built.** A hover draws the window whole, so what `render` and each row call runs at every hover: what the system has is found once, at launch (`fonts::install`, `docs/look.md`), and a list that grows with use draws what is near its box (the history's `list`, the words' `rows_in_sight`, `docs/window.md`). A row's call runs once a row a frame; count what a row asks, not only what the view asks once.
- **A model is loaded while the person speaks, and held only while it is used.** The key's first press starts the loading (`prepare_models`), so the time it takes is spent while the person talks and not after the second press. The two models together hold 2.8 GB; each is let go after ten minutes unused (`IDLE_MODEL`), off the main thread. Nothing loads after the quit's `unload`, so a load begun ahead never outlasts it (`docs/dictation.md`).
- **What is the same each time is worked out once.** The start of post-processing's prompt is read once and kept while it is unchanged (`kotoba_llm_complete`, `docs/dictation.md`): it was three quarters of a short dictation's time. Time a model with `llama_synchronize`, since `llama_decode` returns before the GPU is done.
- **What moves on its own is the system's to draw, at the rate it needs.** Control's frame is Core Animation's (`glow.rs`), drawn with no frame of ours, which the model would wait behind. Whatever moves in a window has WindowServer draw at the screen's rate, about a quarter of a core on a 5K screen at 60 Hz, however small the window and whatever moves; a motion too slow for a frame more to be seen asks for fewer (`Pace::Drift`, `preferredFrameRateRange`). Time a change on screen in WindowServer's CPU (`ps -o time= -p <WindowServer>`), not only in Kotoba's.

## A pass

1. Read the log's last entry: the commit it covers to, and what it left for later. With no entry, take everything.
2. List what is new since its commit (`git log`, `git diff`): the files, and the parts of the window, the pill and the frame they draw.
3. Find the hot paths in it: what `render` and each row call (a disk read, a system call, a lock, a copy of a list, a parse); clocks and timers (does anything wake while nothing moves, or while the window is closed); the main thread and the tap (does either wait); loops off it, and what each turn costs; what grows with use (memory, a model kept, the history drawn whole, files kept under `~/.alkaline/kotoba`).
4. Time each suspect as it is now. At rest: `top -pid <pid> -stats cpu,idlew,mem` with the window closed and open, CPU over 20 seconds from `ps -o time=`, memory from `footprint`. A dictation's parts: `kotoba-core dictate file <wav>` and `clean <key> <file>` from a terminal (`docs/probing.md`, The core from a terminal). A frame: the time from the top of `render` to a `canvas` painted last. A wait on the main thread: a 5 ms timer there that prints any gap over 30 ms. Where the time goes: `sample` on the dev build, which keeps its symbols. Each thing timed twice running, and again after a pause of several seconds, since a quiet Mac takes a moment to wake its sound and GPU.
5. Fix the cause, in the place every caller goes through.
6. Time it again, the same way.
7. Check that nothing is lost: `cargo test -p kotoba-core -p kotoba-app`, the same recordings through `kotoba-core` giving the same words, and a probe copy of each part changed, in each state it has (`docs/probing.md`).
8. Write the log entry.

## Log

### v0.2.1, 2026-12-29: one highlight at a time

From the entry below to the commit that adds this one: one highlight at a time and the engine. With the settings open and untouched: 0.01 s of the processor in ten seconds, 53 MB.

The engine: words cut short are looked at once more as they are shaped. Timed for every app at once with the Mac's own fonts and no window (forty names a page, Chinese, Latin and mixed, on one line and on two), a page of new ones, a roll and a width pulled are what they were, but for Chinese on two lines in a face of its own, 0.61 to 0.82 ms a page of twenty; two thirds of those are looked at again as they first come, and a fifth or fewer of the rest. The check for lit plates is a debug build's alone. A large SVG is drawn in pages that go back to the system, and a picture drawn larger than it is has its own color to its edge (`vendor/gpui/UPSTREAM.md`, 35 to 38).

Left for later: nothing.

### v0.2.1, 2026-12-28: round clips and the settings

From the entry below to the commit that adds this one. With the settings open and untouched: 0.03 s of the processor in ten seconds. A box cuts what it holds to its curves in the engine now (`vendor/gpui`, `scene_mask.rs`), which asks of everything drawn whether it reaches a round corner. Timed in Sekai, three builds turn about (`sekai/docs/optimize.md`): no frame is longer for it.

Left for later: nothing.

### v0.2.1, 2026-12-28: what fades stays

From the entry below to the commit that adds this one: menus, sheets and pages that fade where they stand, a box's edge drawn once, and the shared engine and toolkit. Nothing was found to make faster: each change takes something away from a frame (an offset, a second edge) and adds no call to one.

The engine's part of it (a box's round corners told to what is laid in it, a scroll bar that asks for them, a frame owed when no drawable was had) was timed in Sekai, the build before this work beside this one, turn about: a frame of six kinds of file within 0.03 ms of what it was, the launch the same, nothing taken at rest (`sekai/docs/optimize.md`). The look for what clashes is a debug build's alone.

Left for later: nothing.

Newest first. Each entry: the version and date, the commits covered (`<last entry's commit or tag>..` the commit that adds the entry), what was looked at, what was found and done with the numbers before and after in a table, what was looked at and left as it is and why, and what was left for later.

### v0.2.1, 2026-12-27

`3dcaa71..` the commit that adds this entry: the release of v0.2.0, gpui 0.3.0 and the toolkit from `vendor/`, the studio's icons and file browser, and what came with the standards (the history's search, its delete and undo, Copy Last Dictation, the pill's bars painted by themselves, the clocks that turned each minute gone, a dictation with nowhere to go said). The core's calls timed from a throwaway example over the core, release build, three runs of fifteen calls each, on a made-up year of 8,000 dictations (7 MB); the app from release builds run as probe copies, the old and the new turn about. Several other builds ran on this Mac (load average 40 to 150).

| | Before | This pass |
|---|---|---|
| Memory at rest, no window, a year of history kept | 35 MB | 21 MB |
| The last dictation found at launch, for the menu's Copy Last Dictation | 3.9 to 4.8 ms | 0.11 ms |
| The history looked through for what is too old, after each dictation: kept forever | 3.8 to 4.1 ms | none |
| The same, kept a year | 4.0 to 4.1 ms | 3.0 to 3.2 ms |
| The pill while it listens, CPU over 20 s | 0.35 s | 0.24 to 0.30 s |
| The program | 48.1 MB | 38.9 MB |
| From its start to the settings window open | 693 ms (660 to 742) | 436 ms (402 to 470) |

Found and fixed:
- Copy Last Dictation had the whole history read at launch for its newest line, and the room that took stayed with the process all day. The line is read from the end of the file alone (`dictate::last`), and the whole only where the end has none young enough. A test holds it to the first of the whole history, with a line cut by the part that is read and with a clock set back.
- After each dictation the history was read whole into words to look at each one's time. Kept forever nothing is ever too old, so it is not read; else the time alone is read of each line.
- The pill's bars were painted on the window's clock, 20 times a second, while what they show changes 12 times: they are painted as the voice is heard (`Pill::set_levels`), and the clock turns only while the words are written. Three pictures 300 ms apart show them move as before.

- Two engines for SVGs were linked in, 0.46 for the menu's icons and the shared crates and 0.49 for gpui: one now, and the pictures are the same byte for byte.
- The release is linked as one (`lto = "fat"`, `codegen-units = 1`): a fifth smaller with the engine, and its start is shorter (twelve starts each, turn about).

Looked at and left as they are:
- The pill's window made and its first frame painted: 9 to 14 ms from where dictation opens it.
- At rest with the window closed: 0 to 0.01 s of CPU over 20 s, and 21 MB with no history. No clock turns: the models and the day's look for an update each wait once.
- The history's search at a year of dictations: 6.3 to 7.7 ms a letter typed, on the main thread, all of it the words put in small letters. Kept in small letters they would take as much memory again for as long as the sheet is open.
- Whether the words have somewhere to go (`act::nowhere`) is asked of the app in front off the main thread, with a quarter of a second at most for its answer.

Left for later: from the key itself to the pill, and the memory of the models loaded and let go, which need a dictation run with the person's models; this pass ran none. The code that loads them and lets them go is as it was timed at v0.1.6, but for the ten minutes' wait, which is now one timer.

### v0.2.0, 2026-12-11

`6507745..` the commit that adds this entry: Cohere Transcribe 2 and its Nano (Nano the default), the Whisper models taken out (`dictate::retire`), the punctuation after Chinese and Japanese (`wide_punctuation`), transcribe.cpp 0.6 with the vendored llama.cpp moved to its ggml, and the preferences and lists kept as files in a folder (`told`, `merge`, the folder's watcher, the Customize card, the File menu). The core calls timed from a throwaway example over the core, release build, in seven runs of up to 20,000 calls, the medians; with the person's own three files (12 terms) and with a made-up 200 terms. Post-processing timed with `kotoba-core clean` from v0.1.7 (built in a scratch worktree) and from this pass, on the same three dictations, twice each in turn. The window from a dev build run as a probe copy with its own home.

| | Before | This pass |
|---|---|---|
| A read of the three files (`told::load`), 200 terms | 520 µs | 65 µs |
| A write of the preferences or a list, on the main thread, where the tap is | 5.2 to 5.4 ms | none: on the files' thread |
| The read of the three as a dictation or control starts, on the main thread | 29 µs, more on a slow or synced disk | none: on the files' thread |
| An edit made elsewhere in the 300 ms before Kotoba read it, then a write of the preferences | written over | joined |

Found and fixed:
- `words_in` kept each word once by holding it against every word kept before, two lowercase copies a pair: 520 µs for 200 terms at each read. A set of the lowercase words: 65 µs. The person's 12 terms: 29 µs either way. The same words, in the same order.
- The three files were read and written on the main thread. A write flushes the file (`sync_all`), 5.2 to 5.4 ms a write here, and a folder the person chose can be on a network or synced disk, where a read can wait for a download; the tap is on that thread, so every key on the Mac waited with it. Each read and write now runs on one thread of their own, in the order asked (`on_told_thread`), and the quit waits for it, five seconds at most (`finish_told_jobs`). A probe: a key typed reached the file two seconds after, a word added was written, another folder took its own words, and a key typed 0.7 s before the quit was in the file after it.
- In a probe, an edit made to `preferences.md` elsewhere half a second before Kotoba's timed write was lost: the write came before the watcher's read and wrote over it. Onyx's notes have the same gap. A write now reads the file first and joins a change it has not read yet (`told::save_preferences_over`, `save_words_over`), from the text the write before it left. The same probe again: both edits in the file and the field, and the notice. Three runs with the edit just before and just after a quit: both kept each time.

Looked at and left as they are:
- At rest with the window closed: no CPU over 20 s, no idle wakeups, 19 MB, as at the last pass; the files' thread waits on its channel and the folder is watched only while the window is open. The window open on Dictation: 0.09 s of CPU over 20 s, as before.
- What the Customize card asks at each frame: the folder, its name and whether it is there, 0.74 µs. `told::shown`'s path is worked out from the home each time; it is a string's prefix.
- At launch, before the app runs: `told::settle` 14 µs and `dictate::retire` 14 µs with nothing to move or delete.
- `wide_punctuation`: 0.24 µs on a sentence. `merge::merge` on the person's preferences: 0.85 µs.
- The speech models from a terminal on an 18 s recording, three times each, twice: Cohere Transcribe 2 Nano 0.11 s, Cohere Transcribe 2 0.30 s, Qwen3-ASR 1.7B 0.47 to 0.55 s.
- Post-processing with the llama.cpp moved: the same words, word for word, and as fast. The first dictation after loading 1.45 to 1.55 s against 1.60 to 1.70 s at v0.1.7, a later one 0.36 s against 0.34 to 0.38 s.
- Settings saved by a press (`Config::edit`) still write `config.json` on the main thread, 5 ms each, as before this pass; a press is the person's own, in Kotoba's window, and none happens while they type elsewhere.

Left for later: nothing.

### v0.1.7, 2026-12-09

`2fc58bf..` the commit that adds this entry: the v0.1.6 release, the data folder moved to `~/.alkaline/kotoba` (`paths::root` worked out once a run, `settle`, `other_copy_running`), and the passing notes (`line_noted` beside Updates, the key's refusals, the Login Items pill fading, the daily check saying when GitHub cannot be reached). `paths` timed from a throwaway example over the core, release build, with `HOME` at a scratch folder; the settings at rest from a release build run as a probe copy with its own home. Five other passes were building and timing on this Mac at the same time, so each call was timed in seven runs of up to a million calls and each span at rest three times, and the numbers are the medians.

| | Before | This pass |
|---|---|---|
| The first `paths::root()` of a run with no data folder yet (a new install's first launch), on the main thread before the app starts | 25 to 28 ms | 0.02 ms |

Found and fixed:
- `root` looked for another running Kotoba (`pgrep`, 25 to 28 ms) whenever `~/.alkaline/kotoba` was not there yet, also when there was no `~/.kotoba` to move. It now looks only when there is a folder to move. With one there and another copy running, the look and its answer are the same as before (24 to 27 ms, the folder from before used).

Looked at and left as they are:
- `paths::root()` after the first call: 46 ns, a read of `KOTOBA_HOME` and a copy of the name kept; no `pgrep`, no disk. The root of before, which joined the home folder at each call, took 97 ns. The read of `KOTOBA_HOME` stays at each call, since the tests point it at a new folder each. The Models page asks the disk whether each of the four speech models is here in 2.3 µs a frame, 0.6 µs a row, the stat as at the first pass.
- The move itself with no other copy running was not run whole, since the person's Kotoba runs; `settle`'s tests cover it.
- The passing notes set their timers only as a note is first drawn: two for the note beside Updates (at 6 s and 6.4 s), one for a key's refusal. Nothing is drawn with the window closed, so a daily check that fails then sets none, and its note's time starts when the window shows it. The fades are one-shot animations, which ask for no frame once done. At rest with the window closed: no CPU over 20 s, no idle wakeups, 18 to 19 MB, as at the last pass. The About page open: 0.01 s of CPU over 20 s; after a note came and went (`checkfailed`): 0.05 s; the window closed while a note stood, its timers firing after: none, 0 to 2 idle wakeups.
- The main thread: the new work on it is a note's timer set at a draw or a press and a `Cell` read at each draw; no lock, no disk. `root`'s first call is in `main`, before the app runs and before any other thread or the tap.

Left for later: nothing.

### v0.1.6, 2026-11-24, second pass

`8354b00..` the commit that adds this entry: control's frame and sound redesigned, and the settings' presses that move nothing (rows of one height, `same_room`, notices in the top bar). A release build of `b561c35` against a release build of this pass, each run as a probe copy with its own home, the settings window open. The frame timed over 20 s spans in WindowServer's CPU and Kotoba's, with the frame off, at rest (listening, no voice) and working, on a 5K Studio Display at 60 Hz; each span's cost is what it adds over the frame off. The other apps of the Mac were running, so WindowServer's baseline moved between 2.4 and 3.8 s.

| | Before | This pass |
|---|---|---|
| Control's frame at rest, WindowServer's CPU over 20 s above the frame off | 5.5 to 6.1 s (27 to 30% of a core) | 2.5 to 2.6 s (12 to 13%) |
| The frame working, the same (unchanged by this pass; the spread is the other apps') | 5.1 to 5.9 s | 6.1 to 6.3 s |
| Kotoba's own CPU with the frame shown, over 20 s | 0.1 to 0.2 s | 0.1 to 0.2 s |

Found and fixed:
- The colors' slow turn while control listens (12 degrees a second) was drawn at the screen's rate, and with it WindowServer at 60 frames a second the whole time the frame was up. It now asks for 15 (`Pace::Drift`). Two pictures 5 s apart show the same turn. Asking for up to 20 saved less (2.2 to 3.0 s), and the cost does not fall in step with the rate, so fewer than 15 would save little more.

Looked at and left as they are:
- The frame working costs WindowServer about 30% of a core. The marks slide 260 points a second and need every frame: at 30 a mark jumps 9 points a frame. The cost is WindowServer drawing at the screen's rate whatever moves: a window 40 points tall cost the same as one the size of the screen, the marks alone without the band the same (7.8 s against 8.1), and the wheel of colors drawn at an eighth of its resolution the same.
- `glow::level`, each 80 ms while control listens, on the main thread: 1.4 ms (2.2 at the 90th percentile) for the 36 layers' stroke ends, 1.7% of the thread. The time is Core Animation's commit of 72 implicit animations; setting them without key-value coding was no faster. A key pressed meanwhile waits at most 2.5 ms.
- The settings at rest, after the changes to presses: 0.17 to 0.20 s of CPU over 45 s with the window open and nothing moving (0.4% of a core), and with it closed none, no idle wakeups and 18 MB, as at the last pass. `presence` sets one timer as something closes and none while it is open; `same_room` lays out both words and animates nothing at rest.
- Control's two sounds are 70 KB each, carried in the program and played as dictation's are.

Left for later: nothing.

### v0.1.6, 2026-11-24, first pass

The first pass, over everything: from the repository's start to the commit that adds this entry. A release build of `c8c40ed` against a release build of this pass, each run as a probe copy with its own home and the models of this Mac linked in (Qwen3-ASR 1.7B, Qwen3.5 4B with post-processing on, the person's own instructions and 12 terms). Dictation's stages timed from a throwaway example over the core on a WAV of 9.8 s, one sentence.

| | Before | This pass |
|---|---|---|
| The first dictation after launch or ten idle minutes, from the second press to the words, after 3 s of speaking | 2.79 to 2.92 s | 1.00 to 1.02 s |
| The same after 1 s of speaking | 2.9 s | 1.9 s |
| A later dictation | 0.97 to 1.00 s | 0.95 to 1.00 s |
| The settings window open, nothing moving, CPU over 45 s | 0.20 to 0.34 s (0.7% of a core) | 0.07 to 0.20 s (0.4%) |
| The installer left in `~/.alkaline/kotoba/cache` after an update | 11 MB | none |

Found and fixed:
- The models were loaded at the key's second press, so the first dictation after launch or a while unused waited for them: 0.5 s for the speech model and 1.3 s for the 4B and the fixed start of its prompt, after the person had stopped speaking. They are now loaded at the first press, off the main thread (`prepare_models`, `dictate::prepare`, `clean::prepare`, `control::prepare`, `kotoba_llm_prepare`). The words written are the same, word for word. With speech shorter than the loading, the dictation waits for what is left; the speech model running beside the 4B's loading is slower then (1.3 s against 0.44), and the whole still shorter. A dictation stopped by Escape leaves the models loaded until the ten minutes are up.
- A load begun ahead could start after the quit had let the models go, which ends in ggml's abort. `unload` now closes each engine: nothing loads after it.
- gpui-component's notification list ran its 50 ms clock for the settings window's life; it now runs while there is a notification, and Kotoba shows none. What the window costs at rest now is gpui's display link stepping it, which draws nothing while nothing changed.
- The installer's disk image stayed in the cache after an update; it is deleted once the install is over.

Looked at and left as they are:
- At rest with the window closed: 0% CPU, no idle wakeups, 19 MB. The one clock is the minute's (`release_idle`, the daily update check).
- The event tap, called for every key and click in every app: two atomics, one `isActive`, a send on a channel; on the main thread a match against the two tap keys. No disk, no lock.
- The Models page asks the disk whether each model is here (`installed`, `chosen`) at every frame: 11 µs a frame for its seven rows.
- The history, at a year of this Mac's rate (8,000 dictations, 5.9 MB) kept forever: read in 4 to 8 ms as its sheet opens, once, and read again by `remember` to prune, 4 to 10 ms off the main thread a dictation. Pruning by the first line alone would keep an older line after the clock was set back.
- The microphone takes about 515 ms to start, 450 of it the device waking in `play()` (the Studio Display's microphone). Opened under the chime, the wait would be hidden, but the chime would be in what it hears and a Bluetooth headset would change its mode while the chime plays. The models loading beside it do not slow it: 513 to 515 ms with them, 516 to 536 without.
- Qwen3-ASR 1.7B holds 2.3 GB while loaded, for a file of 1.5 GB: transcribe.cpp reads the weights into buffers of its own and has no option to map the file. The 4B maps its weights from the file and holds 650 MB of its own. Let go, the process goes back from 2.8 GB to 116 MB.
- The pill while it listens: 2.6% of a core, a frame every 80 ms for its bars, most of it in Metal's and Core Animation's threads. `to_whisper`: 0.3 ms for 10 s of sound.

Left for later: nothing.
