# Provider logos

These SVG files are copied unchanged from desktop Mousse
(`mousse-agent/mousse`, `src/renderer/assets/provider-icons`, master at
`f68f12a1a5a5ab176cf6db5b66403435c7b5ce3b`). The phone draws them as native
vectors through `scripts/generate-mobile-tokens.py`; the generated paths in
`MousseMarks.kt` and `MousseMarks.swift` are the same artwork.

Desktop ships these files without a notice of their own. Their sources were
traced by matching each file to its upstream:

- `claude.svg` is byte-identical to Simple Icons' `icons/claude.svg`
  (https://github.com/simple-icons/simple-icons), released under
  CC0 1.0 Universal (public domain dedication).
- Every other file comes from LobeHub Icons' `packages/static-svg/icons`
  (https://github.com/lobehub/lobe-icons). 30 files match its current master byte
  for byte; `copilot-color.svg`, `kimi-color.svg` and `qwen-color.svg` are earlier
  versions of the same files. LobeHub Icons is under the MIT License below.

None of these files is under the GPL or another copyleft licence.

## Trademarks

The logos are trademarks of their owners: Ant Group, Google (Antigravity,
Gemini), Anthropic (Claude), Amazon (AWS), Microsoft (Azure, GitHub, Copilot),
Baseten, Cerebras, Cloudflare, Cohere, Anysphere (Cursor), DeepSeek, Fireworks
AI, Groq, Hugging Face, Moonshot AI (Kimi), Meta, MiniMax, Mistral AI, NVIDIA,
OpenAI, opencode, OpenRouter, Alibaba (Qwen), Together AI, Vercel, xAI, Xiaomi,
Z.ai and Zhipu AI. The phone shows a logo only to name the provider a model runs
on, as desktop Mousse does. It implies no endorsement.

Desktop also imports `xai_logo.webp` (the xAI mark from x.ai), but it draws the
`xai.svg` mark above wherever an xAI logo shows, so the phone has no raster copy.

## LobeHub Icons licence

```
MIT License

Copyright (c) 2023 LobeHub

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
