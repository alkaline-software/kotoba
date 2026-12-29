# Probing

How to look at a state of the window from a script.

## Rules

- Probe with a copy that has its own `KOTOBA_HOME` at a scratch folder. Link `models` there to `~/.alkaline/kotoba/models` to use the models already downloaded. With a home of its own it leaves the person's Kotoba running (`sys::end_other_kotobas`); a Kotoba opened without one ends every other, a probe copy run as the dev bundle too.
- **A copy with a home of its own leaves the person's Mac alone** (`sys::apart`). It is the child of the terminal or the agent that started it and has that one's permissions in the system's eyes, Accessibility among them: it would watch the person's keys, take their shortcut and paste into whatever they are working in. It makes no tap and pastes nowhere, hears a made-up voice in place of the microphone (`Recorder::pretend`), makes no sound, copies on a clipboard of its own (`GPUI_OWN_PASTEBOARD`), stays out of the Dock and does not come in front. `KOTOBA_OUTSIDE=1` gives it the permissions back, for control looked at at work, and `KOTOBA_FRONT=1` brings its window in front.
- **While the person is at the Mac, `KOTOBA_BEHIND=1`** with `KOTOBA_GO` keeps a copy out of their way: every window (the settings, the pill, the frame round the screen, the file browser) past the right edge of the screen farthest right but for a strip a point wide, since one wholly out of sight is not drawn; no icon in the Dock or the menu bar; the keyboard and the front left where they are. A window goes there clear, and shows once it is past the edge: ordered in, one that is past its screen's edge is brought back whole into it by the system. The copy is of the kind the system never brings to the front (`NSApplicationActivationPolicyProhibited`), and gpui's own calls that put a window on the screen, into the Dock or over the whole screen do nothing in it (`sys::stay_behind`), so a window shows only by way of `sys::out_of_sight`: a new kind of window goes through it, or is never seen. It is a copy apart whatever else is set (`KOTOBA_OUTSIDE` and `KOTOBA_FRONT` give it nothing back), what control works out is only printed, the file browser stands in for the system's dialog, and Open at login and the app's own language are left as they are. With no item in the menu bar, `bar` says none and `menushot` does nothing.
- Without it, a copy's window stands over every other app's (`sys::keep_on_top`): a covered window draws nothing and runs no step.
- A synthetic click does not reach a click handler in a background window. Say what was checked and what was not. Keys given to the copy alone (`CGEvent.postToPid`) do reach it, modifiers by themselves among them, so a tap is tried with one: a `flagsChanged` event with the key's flags (`0x100010` for Right ⌘) and one with none.
- A click posted with Control in its flags leaves Control on the next click posted from the same event source, which the menu bar item then takes for a right click. Set every posted click's flags.
- A bare `target/debug/Kotoba` run from a terminal has the terminal's permissions, not its own. Look at permissions in the bundle (`scripts/dev-app.sh`, which passes `KOTOBA_*` through).

## Launches

```
KOTOBA_HOME=<scratch> KOTOBA_SETTINGS=general ./target/debug/Kotoba        # open the settings on a section (general, dictation, control, models, about)
KOTOBA_SHOT=<file.png> KOTOBA_SHOT_AFTER=4 ...                           # a picture of the window, then quit
KOTOBA_GO="history;close;section:control"                                   # steps, the first a second in, then five seconds apart
KOTOBA_GO="wait=600;history;wait=900;shot=<file.png>;quit"                  # with a wait= among them, one after another with those waits alone
```

The picture is taken from inside (`sys::shoot_window`): a process may capture its own window without Screen Recording access.

`KOTOBA_GO` steps (`Kotoba::go_step`):

- `shot=<png>`: a picture there and then, the window left open. `fresh`: the window drawn anew. `quit`.
- `history`, `terms`, `avoid`, `close`: the sheets. `search:<words_with_underscores>` in the history, `forget` its first row, `putback` the last one deleted, `play` the chosen one's recording played or paused (at no volume), `saidmenu` the first row's menu, `forgetall` Delete All and `forgetyes` its confirmation. `keep:<off|day|week|month|year|forever>`: how long the history is kept, chosen, and `keepyes` the question's Delete. `copylast`: the menu's Copy Last Dictation. On a list's sheet, `copyall` is Copy All, `deleteall` Delete All and `deleteyes` its confirmation.
- `keys:<keystroke>`: a key pressed in the window, through its bindings (`keys:cmd-w` closes it).
- `move:<x>:<y>`: the pointer moved there, in points from the window's top left. `click:<x>:<y>`: moved there and pressed, a frame between the press and its release, through the window, so the click's handler runs and what shuts at the one is seen not to open again at the other. `rightclick:<x>:<y>`: the right button's. `drag:<x>:<y>:<x2>:<y2>`: pressed at the first place, carried to the second in six steps and let go. Opening a list shows nothing of what a choice on it does: press the choice, and read `config.json`.
- `wheel:<x>:<y>:<dy>`: the wheel turned there, in points from the window's top left, through the window as the mouse sends it. `carry:<x>:<y>:<x2>:<y2>:<dy>`: a flick begun at the first place whose momentum goes on over the second.
- `words:<terms|avoid>:<words>`: words typed into a list's field and added, as Enter does (a comma for a space). `unword:<terms|avoid>`: the list's first word taken out.
- `tall:<points>`: the settings window that tall, 460 at the least. `size:<w>,<h>`: that wide and that tall, as a hand on its edge makes it: with a list open, the list is seen to go where its field goes. `pick:dictate-key`, `pick:dictate-keep`, `pick:mic`, `pick:file:<preferences|terms|avoid>`, `pick:folder`: the lists that drop down, each while its section shows. `folder:<default|path>`: the folder of the preferences and lists chosen, as its list does (`folder:choose` asks in the file browser). In the file browser, `panelgo:<folder>` and `panelpress:<key>` (the crate's own steps), and `browsershot=<png>`; ↩ in a save's name is tried with a real key (`CGEvent.postToPid`), since a script's types it into the name. `group:<one|two|f>`: on More's list, a kind's keys opened beside it.
- `fstate:<0|1>`: F1 to F12 read as doing what is printed on them (0) or as standard function keys (1), in place of the Mac's setting.
- `hide`: Kotoba stepped back from the front, as it is when the person works elsewhere. Do this first when control acts on another app: a probe's window floats over it, and takes what is read and scrolled. `say:<words_with_underscores>`: words followed by control, as if heard; the steps are real. `control:file:<wav>`: a recording followed, through the speech model. `look:<file>`: what the app in front shows, as an agent reads it. `control`: control's key pressed. `agent:<claude|codex|none>`: the Agent row. `pick:control-key`: its More. `glow:on`, `glow:off`, `glow:think`, `glow:level:<0 to 1>`: the light; `glowshot:<png>`: a picture of its window, with its alpha, to lay over a ground.
- `get`: the lightest speech model not here, downloaded. `clean:<on|off>`: post-processing turned on or off.
- `dark`, `light`: the appearance. `section:<key>`: another section.
- `untrusted`, `trusted`: the permissions drawn as if neither, or both, were given.
- `notice:<words_with_underscores>`: a notice.
- `fnuse:<n>`: Fn's use read as `n` (0 is Do Nothing) in place of the Mac's. `dictatekey:<key>`: the key set (`dictatekey:tap:fn`). `reset`.
- `escape`: Escape, as a press of it stops a dictation. `key`: dictation's key pressed. `dictate:pretend`: the pill listening to a made-up voice. `pillshot:<png>`: a picture of the pill's window. `pill:<words_with_underscores>`: words said in it, as a dictation that failed has them.
- `dictate:file:<wav>`: a 16-bit WAV written down by the model and delivered as the microphone's recording is (with a field of the window focused, into that field). `say -o x.aiff "…"` and `afconvert -f WAVE -d LEI16@16000 x.aiff x.wav` make one.
- `listen:file:<wav>`: the pill listening, with that recording for what the microphone heard, ended by `key` or `escape` as a dictation is. `inwindow`: the settings taken for the window in use, so a dictation goes into the field a `click:` gave the keyboard. `caret:<pid>`: prints what Accessibility says stands before the caret of the first text area in that app's window.
- `reopen`: the settings closed and opened again, and the section they open at printed; the steps after it have no window.
- `away`: prints whether Accessibility is given, the tap on, and the microphone's status.
- `checking`, `uptodate`, `checkfailed`, `found`, `downloading`, `installing`, `installfailed`: each state the Updates row comes to, drawn, its note standing its six seconds from the step; nothing is fetched. `check` is the button's own press, a real check.
- `unopened`: a link no app takes, a made-up one, and the notice of it. A copy a script drives opens nothing else: it prints what it would open.
- `loginwait` (Launch at login waiting on the person in Login Items), `micrefused` (the microphone refused), `keytaken` (dictation's key refused as taken), `dlerror` (a model's download stopped short): the states a press leads to that a probe cannot press its way to.
- `KOTOBA_LANG=<code>` (an environment variable, not a step): the window in that language (`fr`, `de`, `zh-Hant`, …) in place of the system's. `language:<system|code>`: the language list's choice, as a press on it (in the bundle it changes the app's own `AppleLanguages`; set it back with `language:system`). `pick:language`: the list open.
- `menus`: prints the menus at the screen's top and what each holds. `bar`: prints the menu bar item's frame, from the main screen's top left as a click is posted, and whether it is shown. `barswap:<on|off>` and `baricon:<show|hide>`: Swap clicks and Show in menu bar. `login:<on|off>`: Open at login (only in the bundle, `scripts/dev-app.sh`; it changes the Mac's Login Items). `menushot:<png>`: the item's menu shown, and a picture of each of the app's windows taken while it is (`<png>` named `-<n>.png`, the menu the `NSPopupMenuWindow`); the capture draws the menu's glass as flat gray.

`KOTOBA_TAP_DEBUG=1` prints every key, click and change of the modifiers the tap watch is handed. `KOTOBA_AGENT_LOG=<file>` keeps all an agent said and did in a run.

Steps run only with a window: give `KOTOBA_SETTINGS`, or `KOTOBA_SHOT` never fires and the copy never quits. Step back with `hide`, and act in the bundle (`scripts/dev-app.sh`), which holds Accessibility.

## A press, checked

A press moves nothing but what it changes (`docs/design.md`, A press moves nothing), and a picture of each state alone does not show that: a row that grew by one line looks finished on its own. Each state a press leads to is shot beside the state before it, at the same section, language and appearance, from a home whose `config.json` is put back before each shot (a step such as `agent:claude` writes it), and compared:

```
KOTOBA_HOME=<scratch> KOTOBA_SETTINGS=about KOTOBA_SHOT=<dir>/rest.png KOTOBA_SHOT_AFTER=3 ./target/debug/Kotoba
KOTOBA_HOME=<scratch> KOTOBA_SETTINGS=about KOTOBA_GO=uptodate KOTOBA_SHOT=<dir>/uptodate.png KOTOBA_SHOT_AFTER=3 ./target/debug/Kotoba
Rscript scripts/press-diff.R <dir>/rest.png <dir>/uptodate.png
```

It prints, for the rail and the page apart, the box in points that holds every pixel that differs, leaving out the traffic lights, which differ with whether the window has the keys. The box must sit inside the control pressed (the Updates button), beside a row's name on its line for what it says (Up to date., Release notes), in the line under a row's name for what it says, in the window's top for a notice, or in the rail for a dot. A box that reaches a row's or a card's edge, or anything under the control, is a press that moved the layout. A probe whose window was covered at the step runs no step and shows no difference: shoot it again. Done in English and in German and Japanese, whose words run longest; the widths that hold them were measured with the text system (`window.text_system().shape_line`) over every word each control can show, in every language.

## What a press leaves undrawn

A window at rest draws nothing, so a change that asked for no draw is not seen until something else has the window drawn. Each control is hovered and pressed with `move:` and `click:`, and once what moves is over (1.7 seconds: an icon moves for as long as 1.4) the window is pictured, drawn anew and pictured again: `click:740:180;wait=1700;shot=1.png;fresh;wait=150;shot=2.png`. The two are the same, or something changed and did not say so. Every list and sheet is opened and shut so, with Escape, with a press beside it and with a second press on what opened it.

With five thousand dictations in `dictation/history.jsonl` and as many words in `writing/terms.toml`, every page and sheet is opened in a debug build and left alone for ten seconds, and the pill left listening: no `gpui: waste` line is on the standard error.

## Every language

```
Rscript scripts/languages.R <dir>/sheet.png files [steps]
```

One section in all eight languages on one sheet, from a home of its own each: nothing meets, nothing is cut, nothing passes the card's right edge.

## A motion in frames

A picture of either end of a motion is right however it got there. A control that can be pressed back and forth is taken in frames, 1, 30, 60, 100, 160 and 260 ms after the press, there, back and turned round before it arrives, and set side by side (`Rscript scripts/film.R <dir>/film.png <x>,<y>,<w>,<h> <frames>…`). The first frame of one turned round is where the last one was.

## A corner, checked

A sharp corner is a few pixels at a box's corner and does not show in a picture of the whole window. Each rounded box's corners are cut from the probe's picture and enlarged eight times with no smoothing, in both appearances:

```
Rscript scripts/corners.R <dir>/models.png <dir>/corners.png speech-tl=226,80 speech-tr=804,80
```

Each `name=x,y` is a 20-point square from its top left, in points. A corner is round in the strip: nothing of what is inside the box (a washed row, a hover, a row cut by a scroll, a scroll bar) shows square past the curve. A list's corners are shot with a row cut at its edge and the pointer on it (`history;wheel:430:548:-230` cuts one at the history sheet's foot).

## The core from a terminal

`kotoba-core dictate models` lists both kinds of model and whether each is here; `dictate download [key]` fetches one as the settings do (a post-processing key too); `dictate file <wav> [key]` prints the words; `dictate bench <key> <wav>...` loads the model once and prints a line of TSV a file, its seconds of sound, the seconds taken and the words, as heard with no terms, which `scripts/speech-bench.R` runs for every speech model and scores; `clean <key> <words | file>` runs post-processing on words, or on a file a dictation a line, and prints what it wrote and whether it was taken; `control <key> <words | file> [app]` prints the steps for what was said, a line each, and carries out none. The microphone is the app's alone: a process a terminal started is the terminal's in the system's eyes.
