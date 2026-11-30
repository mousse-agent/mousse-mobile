<h1 align="center">Mousse Mobile</h1>

<p align="center">
  <strong>Reach the Mousse computers you already use from your phone.</strong>
</p>

<p align="center">
  <a href="https://github.com/mousse-agent/mousse/releases"><strong>Download Desktop</strong></a> ·
  <a href="#build-from-source"><strong>Build from source</strong></a> ·
  <a href="https://github.com/mousse-agent/mousse-net"><strong>Networking</strong></a> ·
  <a href="https://mousse.work">Website</a>
</p>

<p align="center">
  <a href="https://github.com/mousse-agent/mousse-mobile/pull/1"><img src="https://img.shields.io/badge/status-M0%20skeleton-8a66b6" alt="Status: M0 skeleton" /></a>
  <a href="https://github.com/mousse-agent/mousse-mobile/commits/main"><img src="https://img.shields.io/github/commit-activity/m/mousse-agent/mousse-mobile" alt="Commit Activity" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/mousse-agent/mousse-mobile" alt="MIT License" /></a>
</p>

Mousse Mobile is the open-source native phone app for [Mousse](https://github.com/mousse-agent/mousse). It's a portal to the computers where you run your AI agents. Your computers run the work, and your phone lets you check in and send requests once those features ship.

<p align="center">
  <img src="docs/images/m0-ios.png" alt="M0 on the iPhone simulator showing engine protocol 1.3" width="240" />
  <img src="docs/images/m0-android.png" alt="M0 on the Android emulator showing engine protocol 1.3" width="240" />
</p>

## Status

- **Available today.** Build the SwiftUI and Compose apps from source. Both launch and display **engine protocol 1.3** from the shared Rust core. The Android release build supports upload-key signing.
- **Planned.** Pair with your computers, browse threads, work with agents and bots, and browse workspace files. Pairing is still in development.
- **Using Mousse on your phone today?** See the existing [Mousse mobile and web client](https://github.com/mousse-agent/mousse-client).

## How pairing will work

On the desktop, open **Let a device in**. On the phone, scan the QR code or open the pairing link and enter the code when prompted. For **Pair with IP**, enter the address and code shown on the desktop.

The goal is one desktop pairing flow across connection methods. Planned routes include same Wi-Fi, direct IP, Tailscale, port forwarding, Cloudflare Tunnel, and your own relay. **Mousse Plus relay** is optional and configured on the desktop. Direct SSH from the phone is deferred.

The phone only joins and calls your computers. It never hosts connections, creates invitations, or registers with relays. Pairing requires no account or Mousse ID.

## For developers

The iOS app uses **SwiftUI** and the Android app uses **Kotlin and Jetpack Compose**. Both call the same Rust core through **UniFFI**. The core uses [mousse-net](https://github.com/mousse-agent/mousse-net) as a pinned dependency. The current pin is [an exact upstream commit](https://github.com/mousse-agent/mousse-net/commit/3bdb2163594426aeeb563f65528c78c327497b25) until a version tag is available.

### Build from source

Clone the repo on macOS with Git and Rust installed.

~~~bash
git clone https://github.com/mousse-agent/mousse-mobile.git
cd mousse-mobile
~~~

**iOS** requires Xcode and an Apple silicon Mac. The build produces an arm64 device and simulator XCFramework and an iPhone simulator app targeting iOS 15 or later. Boot an iPhone simulator in Xcode, then run:

~~~bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
./scripts/build-ios.sh
xcrun simctl install booted build/ios/Mousse.app
xcrun simctl launch booted work.mousse.mobile
~~~

**Android** requires JDK 17 or newer, Android SDK 36, and NDK 28.2.13676358. The APK supports Android 7.0 (API 24) and later and includes arm64-v8a and x86_64. Boot an emulator, then run:

~~~bash
export ANDROID_HOME="$HOME/Library/Android/sdk"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358"
rustup target add aarch64-linux-android x86_64-linux-android
./scripts/build-android.sh
"$ANDROID_HOME/platform-tools/adb" install -r android/app/build/outputs/apk/debug/app-debug.apk
"$ANDROID_HOME/platform-tools/adb" shell am start -n work.mousse.mobile/.MainActivity
~~~

On the project Mac, use the NDK at **/Volumes/xt1/plusy/android-sdk/ndk/28.2.13676358** and set **CARGO_HOME** to **/Volumes/xt1/plusy/cargo-home**.

For a signed APK, run **./scripts/build-android.sh release**. On the project Mac, signing defaults to **/Volumes/xt1/plusy/keys/mousse-mobile-upload.properties**. Set **MOUSSE_ANDROID_SIGNING_PROPERTIES** to use another file with **storeFile**, **storePassword**, **keyAlias**, and **keyPassword**. Keep that file and the keystore outside the repo. Find the signed APK at **android/app/build/outputs/apk/release/app-release.apk**.

### Project layout

| Path | What lives there |
| --- | --- |
| [core/](core/) | Shared Rust core and UniFFI binding generator |
| [ios/](ios/) | SwiftUI app |
| [android/](android/) | Kotlin and Compose app |
| [scripts/](scripts/) | iOS and Android build scripts |

## Roadmap

- [x] **M0** Native app skeleton and engine version screen
- [ ] **M1** Wire protocol contract tests
- [ ] **M2** Device identity and secure key storage
- [ ] **M3** Pairing over LAN, IP, Tailscale, and port forwarding
- [ ] **M4** Connection status and reconnect
- [ ] **M5** Cloudflare Tunnel, self-hosted relay, and Mousse Plus relay
- [ ] **M6** Computers and threads list
- [ ] **M7** Thread view and transcript history
- [ ] **M8** Sending messages, attachments, and pictures
- [ ] **M9** Bots
- [ ] **M10** Questions, approvals, run controls, and model picker
- [x] **M11** Browse workspace files and preview text and images. Mobile terminals are deferred.
- [ ] **M12** Physical-device checks and release builds

## Contributing

Follow [MooStack](https://github.com/mousse-agent/mousse/tree/master/moostack/skills) and the [mobile slice rules](AGENTS.md). Keep each slice independently mergeable in one PR. Verify what changed where people will see it and include evidence in the PR.

## License

[MIT](LICENSE).
