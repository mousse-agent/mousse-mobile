# Mousse Mobile

The open-source phone app for [Mousse](https://github.com/mousse-agent/mousse): a portal on your phone to the Mousse computers you already use. It is built natively (Swift on iOS, Kotlin on Android) on a shared Rust core that uses [mousse-net](https://github.com/mousse-agent/mousse-net), so the phone pairs the same ways Mousse desktop does. Work in progress.

## Build on macOS

The Rust core reads the wire version from the pinned mousse-net dependency.
M0 uses the protocol crate. Android's platform verifier is needed when the app
adds transport support.

- iOS requires Xcode and Rust targets aarch64-apple-ios and
  aarch64-apple-ios-sim. Run **scripts/build-ios.sh** to build the XCFramework
  and the iPhone simulator app in **build/ios**. Install the app with
  **xcrun simctl install booted build/ios/Mousse.app** and launch
  **work.mousse.mobile**.
- Android requires JDK 17 or newer, SDK 36, NDK 28.2.13676358, and Rust targets
  aarch64-linux-android and x86_64-linux-android. Run **scripts/build-android.sh**
  for a debug APK, or pass **release** for a signed APK. Output is under
  **android/app/build/outputs/apk**. On the project Mac, point
  **ANDROID_NDK_HOME** at **/Volumes/xt1/plusy/android-sdk/ndk/28.2.13676358**
  and **CARGO_HOME** at **/Volumes/xt1/plusy/cargo-home**.

Android release signing defaults to
**/Volumes/xt1/plusy/keys/mousse-mobile-upload.properties**. Override it with
**MOUSSE_ANDROID_SIGNING_PROPERTIES**. The file supplies storeFile,
storePassword, keyAlias, and keyPassword. Keep it and the keystore outside
the repo.
