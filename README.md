<p align="center"><img src=".github/readme.gif" alt="A screen with Mail in front: ⌘⇧D pressed, a pill comes down from the top of the screen while a sentence is spoken, and ⌘⇧D again writes it where the cursor is, without its ums; the same in Notes with Chinese and English in one sentence; then ⌥⌘K, a frame round the screen, and Safari opened by what was said." width="100%"></p>

# Kotoba

言葉, "words". Dictation anywhere on your Mac: press a shortcut in any app, speak, and the words are written where the cursor is. A speech model on your Mac writes down what you said, and, when you turn it on, a small language model tidies it up while keeping to what you said. Nothing you say leaves the machine.

Kotoba is a menu bar app by [Alkaline Software](https://github.com/alkaline-software), the dictation of [Emaki](https://github.com/alkaline-software/emaki) in an app of its own.

## Install

Download `Kotoba-mac-arm64.dmg` (Apple silicon) or `Kotoba-mac-x64.dmg` (Intel) from the [latest release](https://github.com/alkaline-software/kotoba/releases/latest), open it, and drag Kotoba to Applications. It updates itself from Settings, About.

## Use

1. Open Kotoba. Its leaf is in the menu bar: a click opens the settings, a right click shows its menu. The first time, it opens the settings on **General**: allow the microphone (to hear you) and Accessibility (for the shortcut in any app, and to paste there).
2. In **Models**, download a speech model. Qwen3-ASR is best with speech that mixes languages; Cohere Transcribe 2 is the most exact in one language, and its Nano the fastest.
3. Press the shortcut (⌘⇧D, or another key or a modifier tapped alone, such as Right ⌘, under More), speak, and press it again. Esc cancels, while it listens or while it writes.

Where there is nowhere to type, the words are left on the clipboard and Kotoba says so. The last dictation can be copied from the menu bar's menu at any time, and the history, in **Dictation**, can be searched, and one dictation in it deleted.

To control the Mac by voice, press the Control shortcut (⌥⌘K), say what you want in any language, and press it again: "open Safari", "new tab and go to apple.com", "全选然后复制". Allow Accessibility, and download a post-processing model as well as a speech model. What needs the screen read, such as replying to someone, goes to your own Claude Code or Codex if you choose one in **Control**. Only then does anything leave your Mac: what you say, and what the agent reads on the screen.

Post-processing is in **Models**. **Dictation** holds your Preferences for it, the Terms written exactly as you save them, the words to Avoid, and the history of what you said.

## How it is built

Rust and [GPUI](https://www.gpui.rs), Zed's toolkit, with [gpui-component](https://github.com/longbridge/gpui-component). Speech runs on [transcribe.cpp](https://crates.io/crates/transcribe-cpp), post-processing on llama.cpp's library built against the same ggml. Kotoba is for macOS alone, on Apple silicon and Intel.

## Development

```
cargo test -p kotoba-core
cargo build -p kotoba-app && scripts/dev-app.sh
```

Building needs CMake (`brew install cmake`). `AGENTS.md` says how the pieces fit and where each part's notes are; `docs/release.md` is the release.

## License

MIT
