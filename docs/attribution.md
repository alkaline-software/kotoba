# Attribution

Code and ideas taken from others, with their notices. The crates linked in, the faces and the icons have theirs in `crates/kotoba-app/assets/licenses.txt`, which `scripts/licenses.R` gathers, with this page at its head, and the app shows (Settings, About, Licenses).

- **GPUI** (https://github.com/zed-industries/gpui), Apache-2.0, Copyright Zed Industries, Inc. What draws every window: a changed copy, with the changes in `vendor/gpui/UPSTREAM.md`.
- **GPUI Kit** (https://github.com/longbridge/gpui-kit, gpui-component before), Apache-2.0, Copyright 2024 - 2026 Longbridge. The controls: a changed copy, with the changes in `vendor/gpui-component/UPSTREAM.md`. Its text view, which draws markdown that is only read, is the one from before 1.1.0 and has gone its own way since.
- **llama.cpp** (https://github.com/ggml-org/llama.cpp), MIT. It runs the models that clean up what was said (`vendor/llama.cpp`, with its changes in its `UPSTREAM.md`). Its notice is below.
- **Kubai Icons** (https://icons.kubai.design), MIT, Copyright (c) 2026 Kubai087 and the Kubai Icons contributors. The window's icons, the languages' flags and what files and folders wear are the studio's set (`crates/icons`), Kubai's and in its hand the ones it has none of; the license is in the crate's `assets/KUBAI-LICENSE`.
- **LobeHub Icons** (https://github.com/lobehub/lobe-icons), MIT, Copyright (c) 2023 LobeHub. The marks of the models' makers (`assets/icons/makers/`), with the license beside them. A mark is its owner's.
- **Simple Icons** (https://simpleicons.org), CC0-1.0. The agents' marks, Claude's and OpenAI's (`assets/icons/agents/`). A mark is its owner's.

## llama.cpp

https://github.com/ggml-org/llama.cpp, MIT.

Copyright (c) 2023-2026 The ggml authors

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
