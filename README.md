> [!WARNING]
> **This repo is deprecated and no longer maintained.** The Mousse phone app now lives in [mousse-client](https://github.com/mousse-agent/mousse-client). This repo is read-only: no new builds, fixes or releases will land here. Please open new issues and pull requests in [mousse-client](https://github.com/mousse-agent/mousse-client).

<p align="center">
  <img src="design/mousse-logo.svg" alt="Mousse logo" width="120" />
</p>

<h1 align="center">Mousse Mobile</h1>

<p align="center">
  <strong>Your Mousse computers, in your pocket.</strong>
</p>

<p align="center">
  <a href="https://github.com/mousse-agent/mousse-mobile/releases"><strong>Download for Android</strong></a> ·
  <a href="https://github.com/mousse-agent/mousse"><strong>Mousse Desktop</strong></a> ·
  <a href="https://github.com/mousse-agent/mousse-net"><strong>Networking</strong></a> ·
  <a href="https://mousse.work">Website</a> ·
  <a href="docs/">Docs</a>
</p>

<p align="center">
  <a href="https://github.com/mousse-agent/mousse-mobile/actions/workflows/ci.yml"><img src="https://github.com/mousse-agent/mousse-mobile/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI" /></a>
  <a href="https://github.com/mousse-agent/mousse-mobile/releases"><img src="https://img.shields.io/github/v/release/mousse-agent/mousse-mobile?include_prereleases&label=test%20build" alt="Latest test build" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/mousse-agent/mousse-mobile" alt="MIT License" /></a>
</p>

Mousse Mobile is the free, open-source phone app for [Mousse](https://github.com/mousse-agent/mousse), for Android and iPhone. It's a portal to the computers where you run Mousse: your computers do the work, and the phone only connects to them. It never hosts anything.

- **Your computers and threads** — See each paired computer and its threads live, read history and watch replies arrive.
- **Talk to your agents** — Send text and pictures, answer questions and approvals, steer or stop a run, and pick the model, effort and access.
- **Bots and files** — Chat with bots your computer shares with you, and browse workspace files with text and picture previews.
- **Anywhere** — Same Wi-Fi works with no internet. Away from home, use the routes your desktop sets up: Cloudflare Tunnel, your own relay, or the optional paid Mousse Plus relay. Everything works without Plus, and there is no account.

> **Early test builds.** Not in any app store yet. No terminal, voice dictation or Pair with IP yet. [Issues and PRs](https://github.com/mousse-agent/mousse-mobile/issues) are welcome.

## Get started

1. **Android:** download the latest test build (`.apk`) from [Releases](https://github.com/mousse-agent/mousse-mobile/releases) and sideload it. It needs a 64-bit ARM phone on Android 7.0 or later. **iPhone:** no test build yet; [build from source](docs/development.md#build-from-source).
2. On your computer, open **Let a device in** in desktop [Mousse](https://github.com/mousse-agent/mousse).
3. On the phone, scan the QR code, or open or paste the link and enter the code. Approve on the desktop if it asks.

## For developers

SwiftUI (iOS) and Kotlin with Jetpack Compose (Android) on one shared Rust core built on [mousse-net](https://github.com/mousse-agent/mousse-net). Building needs a Mac with Rust; see [Development](docs/development.md) for the full setup:

```bash
git clone https://github.com/mousse-agent/mousse-mobile.git && cd mousse-mobile
./scripts/build-android.sh   # or ./scripts/build-ios.sh
```

- **More:** [Development](docs/development.md) (architecture, build, CI, tests) · [Wire contracts](contracts/README.md) · [Release and real-phone checks](docs/e2e-test.md) · [Roadmap](docs/roadmap.md) · [Design](docs/mobile-design.md) · [Thread controls](docs/phone-controls.md)
- **Contributing:** Follow [MooStack](https://github.com/mousse-agent/mousse/tree/master/moostack/skills) and the [mobile rules](AGENTS.md). One small, self-contained PR at a time.
- **License:** [MIT](LICENSE)
