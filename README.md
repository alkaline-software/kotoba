<p align="center"><img src=".github/readme.gif" alt="A screen with Mail in front: the right ⌘ tapped, a pill comes down from the top of the screen while a sentence is spoken, and another tap writes it where the cursor is, without its ums; the same in Notes with Chinese and English in one sentence; then the right ⌥ tapped, a frame round the screen, and Safari opened by what was said." width="100%"></p>

# Kotoba

言葉, "words". Dictation anywhere on your Mac: press a shortcut in any app, speak, and the words are written where the cursor is. A speech model on your Mac writes down what you said, and, when you turn it on, a small language model tidies it up while keeping to what you said. Nothing you say leaves the machine.

Kotoba is a menu bar app by [Alkaline Software](https://github.com/alkaline-software), the dictation of [Emaki](https://github.com/alkaline-software/emaki) in an app of its own.

## Install

Download `Kotoba-mac-arm64.dmg` (Apple silicon) or `Kotoba-mac-x64.dmg` (Intel) from the [latest release](https://github.com/alkaline-software/kotoba/releases/latest), open it, and drag Kotoba to Applications. It updates itself from Settings, About.

## Use

1. Open Kotoba. Its leaf is in the menu bar: a click opens the settings, a right click shows its menu. The first time, it opens the settings on **General**: allow the microphone (to hear you) and Accessibility (for the shortcut in any app, and to paste there).
2. In **Models**, download a speech model. Qwen3-ASR is best with speech that mixes languages; Cohere Transcribe 2 is the most exact in one language, and its Nano the fastest.
3. Tap the ⌘ key at the right of the space bar, speak, and tap it again. Tap once more for the next sentence, while the last is still being written. Esc cancels; what you said for longer than some ten seconds is kept in the history even then. The shortcut is yours to change in **Dictation**: press other keys in its field, or choose another modifier or an F key under More.

Where there is nowhere to type, the words are left on the clipboard and Kotoba says so. The last dictation can be copied from the menu bar's menu at any time, and the history, in **Dictation**, keeps each dictation's words with its recording, to read, search, play and delete, for as long as you say.

To control the Mac by voice, tap the ⌥ key at the right of the space bar, say what you want in any language, and tap it again: "open Safari", "new tab and go to apple.com", "全选然后复制". Allow Accessibility, and download a post-processing model as well as a speech model. What needs the screen read, such as replying to someone, goes to your own Claude Code or Codex if you choose one in **Control**. Only then does anything leave your Mac: what you say, and what the agent reads on the screen.

Post-processing is in **Models**. **Dictation** holds your Preferences for it, the Terms written exactly as you save them, the words to Avoid, and the history of what you said.

## How it is built

Rust and [GPUI](https://www.gpui.rs), Zed's toolkit, with [GPUI Kit](https://github.com/longbridge/gpui-kit). Speech runs on [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp), post-processing on llama.cpp's library built against the same ggml. Kotoba is for macOS alone, on Apple silicon and Intel.

## Development

```
cargo test -p kotoba-core
cargo build -p kotoba-app && scripts/dev-app.sh
```

Building needs CMake (`brew install cmake`). `AGENTS.md` says how the pieces fit and where each part's notes are; `docs/release.md` is the release.

## Acknowledgments

Kotoba is built on the work of others. Our thanks to the people behind:

- **[GPUI](https://github.com/zed-industries/gpui)** by Zed Industries, which draws every window, and **[GPUI Kit](https://github.com/longbridge/gpui-kit)** by Longbridge, the controls in it. Kotoba carries copies of both with changes of its own.
- **[transcribe.cpp](https://github.com/handy-computer/transcribe.cpp)** by Handy, which writes down what is said, and **[llama.cpp](https://github.com/ggml-org/llama.cpp)** by the ggml authors, which runs the models that tidy it up.
- **[CPAL](https://github.com/RustAudio/cpal)** by RustAudio, which hears the microphone, and **[objc2](https://github.com/madsmtm/objc2)** by Mads Marquart and Steven Sheldon, for the calls to macOS.
- **[Kubai Icons](https://icons.kubai.design)**, the icons, with ours drawn in their hand; **[LobeHub Icons](https://github.com/lobehub/lobe-icons)** and **[Simple Icons](https://simpleicons.org)**, for the marks of the models and the agents.

Where each is used, with its license, is in [the attribution](docs/attribution.md) and [the notices](crates/kotoba-app/assets/licenses.txt).

## License

MIT
