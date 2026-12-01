# Development

How the app is built, tested and released. For the short version, see the
[README](../README.md).

## Architecture

- **iOS** uses SwiftUI. **Android** uses Kotlin and Jetpack Compose.
- Both call one shared **Rust core** ([core/](../core/)) through **UniFFI**.
  The core handles identity, pairing, connections, status, threads, sending,
  bots and workspace files.
- The core uses [mousse-net](https://github.com/mousse-agent/mousse-net)
  (`mousse-net-core` and `mousse-net-io`) as a pinned dependency. The current
  pin is tag **v1.3.0** in [core/Cargo.toml](../core/Cargo.toml). Pin by tag, or
  by full commit until a tag exists, and never copy engine code.
- The phone only joins and calls your computers. It never listens, creates
  invitations or registers with relays. Pairing needs no account or Mousse ID.
  Mousse Plus is configured on the desktop; the phone only uses the host's
  signed manifest. The full rules are in [AGENTS.md](../AGENTS.md).

### Project layout

| Path | What lives there |
| --- | --- |
| [core/](../core/) | Shared Rust core and UniFFI binding generator |
| [ios/](../ios/) | SwiftUI app |
| [android/](../android/) | Kotlin and Compose app |
| [contracts/](../contracts/) | Wire contract tests against the pinned mousse-net |
| [design/](../design/) | Shared design tokens |
| [scripts/](../scripts/) | Build and release scripts |
| [version.properties](../version.properties) | App version and build number |

## Build from source

Clone the repo on macOS with Git and Rust installed.

~~~bash
git clone https://github.com/mousse-agent/mousse-mobile.git
cd mousse-mobile
~~~

**iOS** requires Xcode and an Apple silicon Mac. The build produces an arm64
device and simulator XCFramework and an iPhone simulator app targeting iOS 15
or later. Boot an iPhone simulator in Xcode, then run:

~~~bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
./scripts/build-ios.sh
xcrun simctl install booted build/ios/Mousse.app
xcrun simctl launch booted work.mousse.mobile
~~~

**Android** requires JDK 17 or newer, Android SDK 36, and NDK 28.2.13676358.
The APK supports Android 7.0 (API 24) and later and includes arm64-v8a and
x86_64. Boot an emulator, then run:

~~~bash
export ANDROID_HOME="$HOME/Library/Android/sdk"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358"
rustup target add aarch64-linux-android x86_64-linux-android
./scripts/build-android.sh
"$ANDROID_HOME/platform-tools/adb" install -r android/app/build/outputs/apk/debug/app-debug.apk
"$ANDROID_HOME/platform-tools/adb" shell am start -n work.mousse.mobile/.MainActivity
~~~

On Windows, use `scripts\android.ps1`; see [Android on Windows](android-on-windows.md).

On the project Mac, use the NDK at
**/Volumes/xt1/plusy/android-sdk/ndk/28.2.13676358** and set **CARGO_HOME** to
**/Volumes/xt1/plusy/cargo-home**.

### Signed Android builds

Run **./scripts/build-android.sh release**. On the project Mac, signing
defaults to **/Volumes/xt1/plusy/keys/mousse-mobile-upload.properties**. Set
**MOUSSE_ANDROID_SIGNING_PROPERTIES** to use another file with **storeFile**,
**storePassword**, **keyAlias**, and **keyPassword**. Keep that file and the
keystore outside the repo. The signed APK is at
**android/app/build/outputs/apk/release/app-release.apk**.

## Releases

Test builds are made locally with `scripts/release-android.sh` and
`scripts/release-ios.sh`, then published as prereleases on
[Releases](https://github.com/mousse-agent/mousse-mobile/releases). The steps,
iOS signing settings, checksums and later store uploads are in
[Test Mousse on real phones](e2e-test.md).

## Testing

- **Rust core:** `cargo test --locked --manifest-path core/Cargo.toml`. This
  includes the pairing and app tests in [core/tests/](../core/tests/).
- **Wire contracts:** the joiner contract test replays mousse-net's own
  vectors against the pinned engine. See [contracts/README.md](../contracts/README.md),
  including how to prove it fails.
- **Android unit tests:** `./gradlew :app:testDebugUnitTest` in
  [android/](../android/).
- **Real phones:** the checklist for each route and feature is in
  [Test Mousse on real phones](e2e-test.md).
- **Speed:** the timing log, the on-phone cache and the shaped-link harness in
  [tools/perf-link](../tools/perf-link/) are described in [Speed](performance.md).

Each new check needs a must-fail control.

## CI

[ci.yml](../.github/workflows/ci.yml) runs on every pull request and on pushes
to `main`:

- **Rust:** `cargo fmt --check`, Clippy and `cargo test --locked` on Linux.
- **Android:** builds the debug APK and runs the Android unit tests on Linux.
- **iOS:** builds the XCFramework and the unsigned simulator app on macOS.

## Contributing

Follow [MooStack](https://github.com/mousse-agent/mousse/tree/master/moostack/skills)
and the [mobile rules](../AGENTS.md). Keep each slice independently mergeable
in one PR. Verify what changed where people will see it and include evidence
in the PR.
