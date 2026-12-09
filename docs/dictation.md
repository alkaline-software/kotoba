# Dictation

About `crates/kotoba-core/src/dictate.rs`, `clean.rs`, `native/llm.cpp`, `build.rs`, and in the app `kotoba.rs` (running it), `pill.rs`, and the tap, paste and sounds in `sys.rs`. Lifted from Emaki, where `docs/composer.md` ("Dictation" to "In other apps") has the longer story.

## Rules

- A speech model and a post-processing model are let go before the process exits (`dictate::unload`, `clean::unload`, at quit in `main.rs` and in the CLI). Metal's device is torn down at exit, and ggml aborts the process if a model still holds its memory then.
- Nothing on the main thread waits on a model, except at quit. `dictate`'s `LOADED` is held through a load and `RUN` through a run, and `clean`'s `LOADED` through all of a rewriting, seconds on a long dictation. The minute's `release_idle` and the Remove button take them off the main thread: at the app's clock, a tick that met a model at work held the window, and the tap with it, until the model was done.
- A chime is played on a thread of its own (`sys::play_sound`). `NSSound`'s `play` waits for the Mac's sound output to wake, about 450 ms once it has been quiet for a few seconds and about 10 while it is awake. On the main thread that held the pill: its first frame was drawn at nothing, the next came after its 220 ms of motion were over, and it appeared whole, though never when dictating again soon after. The microphone's 300 ms are counted from when the chime began, which `play_sound` says, so the chime stays out of what it hears.
- The start of post-processing's prompt is read once. All before the last turn (the person's instructions, the rules, the terms, the examples) is the same from one dictation to the next, and reading it took three quarters of a short dictation's time: 685 ms of 900 on the 4B. `kotoba_llm_complete` keeps a copy of the model's memory once it has read that part (68 MB on the 4B, for as long as the model is loaded), goes on from it while the start is the same, and reads it anew when the instructions or terms changed. What the model writes is the same word for word. A copy and not `llama_memory_seq_rm`: Qwen3.5 keeps a recurrent state, and a partial removal is refused. `llama_decode` returns before the GPU is done: time a read with `llama_synchronize`.
- No model ships with the app, in the bundle or the repository: each is downloaded by the person from Settings, Models, into `~/.alkaline/kotoba/models`. With none there, the key opens that section and nothing listens.
- Every bundle carries `NSMicrophoneUsageDescription` (`dev-app.sh`, `make-app.sh`, and `crates/kotoba-app/macos/Info.plist` merged by cargo-packager), and the notarized one is signed with the audio-input entitlement (`macos/Kotoba.entitlements`). Without the line the system ends an app that opens the microphone; without the entitlement, under the hardened runtime, it hands the app silence.
- libllama runs on transcribe.cpp's ggml (`vendor/llama.cpp/UPSTREAM.md`). Two copies of ggml in one program clash.
- Whisper is never handed a recording with no voice (`speech_span`).
- Post-processing is taken only when it keeps to what was said (`clean::accept`).
- Nothing here waits on the settings window: the work runs on the app's clock, and the window may be closed throughout.

## The models

Four speech models (Qwen3-ASR 1.7B and 0.6B, Whisper Large v3 Turbo and Small), each hearing many languages and two mixed in one sentence, run on the GPU by transcribe.cpp. Three post-processing models (Qwen3.5 4B, 2B, 0.8B) run by libllama. A download goes on from where it was cut off, at a fixed commit, and the file takes its name only once its SHA-256 is the published one. Any number download at once (`Kotoba::download_model`), each on its own thread. A model is loaded as the key starts a dictation or control, and let go after ten minutes unused (`release_idle`, on a one-minute clock in `Kotoba::new`). The loading runs while the person speaks (`prepare_models`): the speech model (`dictate::prepare`), then the language model with the fixed start of its prompt read (`clean::prepare`, or `control::prepare` for control), off the main thread; each returns at once when it is done already. Loaded at the second press, the first dictation after launch or ten idle minutes took 2.9 s to write a sentence where the next took 1.0. `unload` lets a model go for good, at quit: nothing loads after it, so a load begun ahead cannot outlast the quit; a model removed is let go with `let_go`, and loads again when next used.

## A dictation

The key (`app.dictate_key`, ⌘⇧D unless the settings say another) or a tap of modifiers alone starts it (`toggle_dictation`):

1. Two soft notes rising, played at 0.2 of full volume, and the microphone opened 300 ms later so the chime is not heard. The pill comes down from the top of the screen.
2. Listening: the pill's bars follow the voice (`tick_dictation`).
3. The key again: two notes falling; the pill's bars run as a wave while the model writes (`write_down`). What was heard is spelled with the terms, post-processed when that is on, kept in the history, and delivered (`deliver_dictated`).

**Where the words go** is decided when they are ready. In another app they are pasted: the general pasteboard is set (marked `org.nspasteboard.TransientType`, which clipboard managers skip) and ⌘V posted, and what it held is put back 600 ms later unless something else was copied meanwhile. In Kotoba's own window the field with the keyboard takes them as typed (`dispatch_keystroke`, deferred until the update is over and sent through the window, never its leased root view). Without Accessibility they are left on the clipboard and the settings ask for it. In Kotoba's window with no field to take them, they are left on the clipboard with nothing said: they are in the history too, and a line saying so pushed the page down.

**Escape** stops a dictation while the microphone starts, while it listens, and while the words are being written, up to the moment they appear, with no chime (`cancel_dictation`): in Kotoba's window by a capture-phase action, in other apps by the tap, which keeps Escape from that app only then. Stopped while writing, the pill goes at once and what comes back is passed over: nothing is pasted, nothing goes in the history, and post-processing does not start. The models stop where they can (`dictate::Stop`): Whisper between its steps, the clean-up's at its next token, and Qwen3-ASR, which transcribe.cpp checks only before a run, when that run ends, so the work can go on for a moment after the pill has gone. `dictate::RUN` is held while a model writes: the next dictation waits for it, and `unload` does too, since a run's session holds the model and quitting under one ends in the crash the first rule names. The dictation's key does nothing while the words are being written.

**The microphone** is the one the system has for input (System Settings, Sound, Input) unless Dictation, Input, names one (`app.dictate_mic`, by Core Audio's id for it, which outlives unplugging it; `dictate::microphones`). One chosen and not connected is passed over for the system's, and the field says it is not connected. The system's input was all there was, and a microphone chosen in another app (a call's, a recorder's) is not the system's: Kotoba heard the Mac's own from across the room and the person had to speak loud. Each dictation writes to stderr which it listened to, with its channels and rate. `kotoba-core dictate mics` lists them by id.

**The channels** that carry sound are averaged, and one twenty decibels or more under the loudest is left out (`to_whisper`): an audio interface gives its microphone on one input and next to nothing on the rest, and averaged with them the voice came in at a half or a quarter of its loudness.

**A voice** (`speech_span`) is two and a half times its room's level, four times in a quiet room up to `CLEAR` (0.008), and over `QUIET` (0.003) whatever the room, for a quarter of a second in all. A fixed 0.008 left a quiet microphone's voice, ten times its room, unheard, and cut its softer last words off; a quiet room's hiss swinging threefold must stay no voice. Checked with `kotoba-core dictate file` on WAVs of one voice at several loudnesses and channel counts, and of rooms alone.

**A recording of exact zeros** is the system refusing the microphone, which it does with silence and not an error: the pill says "No sound" and the settings open on General, where the permissions are.

## Keys in other apps

`sys::outside_keys` is a `CGEventTap` at the session level, active, on the main run loop. It sees modifier changes (for a tap), dictation's key when it is a key (kept from that app, matched by its key code on the US layout) and Escape while dictation listens or writes. It re-enables itself when the system disables it for a timeout, and it ignores everything while Kotoba is in front, where AppKit's local monitor (`sys::key_events`) and gpui's binding see the keys. Both need nothing more than Accessibility, and nothing on a Mac sees another app's keys without it.

**Modifiers alone are chosen, not pressed**, from the list under More (`dictate::TAPS`): Right ⌘, ⌥, ⇧, ⌃, Fn and the pairs. A tap is the keys held between nothing held and nothing held, with no key or click among them (`dictate::TapWatch`).

**An F key may be dictation's key alone**, F1 to F20 (`dictate::f_key`, the Mac's codes in `sys::key_code`): pressed in the key's field, or chosen under More. Any other key wants ⌘ or ⌥. A keyboard made for it can send F13 to F20, which nothing on a Mac uses. AppKit gives every F key the function flag; gpui and the tap leave it out, so `f13` matches with or without Fn held.

**Fn has a job of the Mac's own** unless the person gives it up (Keyboard settings, "Press 🌐 key to"). **F1 to F12 on an Apple keyboard do what is printed on them** unless Fn is held, or "Use F1, F2, etc. keys as standard function keys" is on (`com.apple.keyboard.fnState`); pressed alone, the key never reaches Kotoba. With either chosen and the Mac's own use in place, a line under the key's row says so, with a button to Keyboard settings; it is read again whenever the window comes back (`read_key_use`).

## Post-processing, preferences and terms

As Emaki has them (`../emaki/docs/composer.md`, Post-processing and Preferences and terms). Preferences are the person's own words, first in the system turn. Terms are added several at once, handed to the speech model as vocabulary and spelled as saved by `dictate::spell`, before post-processing and again after. The 4B does not follow a preference the examples show against (no punctuation in Chinese, digits in prose); that is the model's limit.

**Avoid** (`app.dictate_avoid`) is the person's list of words never to be written, kept and added as terms are. `dictate::avoid` leaves each out wherever it stands as a whole word, in any capitals, with the comma it leaves at a clause's start or end, the extra space, and the capital a sentence began with. It runs on what was heard, after `spell` and before post-processing sees it, and again on what the model wrote, so it holds with post-processing off; the history keeps what was heard whole.

## The history

What the model writes is kept for as long as the settings say (`app.dictate_keep`): not at all, a day, a week (the default), a month, a year or always, a line of JSON a dictation in `~/.alkaline/kotoba/dictation/history.jsonl`, with what was heard beside it when post-processing changed it. A shorter time trims the file at once. Show History, in Dictation, opens it on a sheet over the settings.

## The pill

`pill.rs`, Emaki's whole: a black pill hanging from the top edge of the screen under the pointer, the wave at its left and the voice at its right, as wide as the notch and a side each on a screen with one. It is exactly as tall as the menu bar on its screen (`PillPlace::bar`: what the menu bar leaves of the screen, since `NSStatusBar`'s thickness said 22 over a bar 30 tall), or the notch. Its sides curve out into the screen's top edge, as a notch's do, so it is drawn as one path (`paint_shape`), and its window is that much wider (`FLARE`). It is gpui's PopUp kind made borderless (`sys::float_pill`), so the system lets it stand over the menu bar, never takes the keyboard or the pointer, and is not hidden when Kotoba is not in front. The notch layout has not yet been looked at on a notched screen. While the words are written the wave moves about 30 times a second on a clock of its own (`WAVE_TICK`), never at every frame the display has: writing can take a while, and the display's rate cost the pill twice as much.
