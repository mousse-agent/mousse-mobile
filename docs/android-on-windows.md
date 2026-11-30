# Android on Windows

Build, test and run the Android app on a Windows 11 PC. iOS still needs a Mac.
One entry point does it all, from PowerShell in the repo:

~~~powershell
scripts\android.ps1 setup-env        # check or install everything, write android-env.ps1
scripts\android.ps1 build            # debug APK (arm64-v8a + x86_64)
scripts\android.ps1 build release    # signed release: runs scripts/release-android.sh
scripts\android.ps1 test             # Android unit tests (same task as CI)
scripts\android.ps1 test rust        # Rust core tests on the Windows host
scripts\android.ps1 emulator         # boot the headless x86_64 emulator (-Window to see it, -Stop to kill it)
scripts\android.ps1 install          # install the debug APK and open the app
scripts\android.ps1 shot [file.png]  # screenshot of the device
~~~

It runs the same bash build scripts as macOS and CI through Git Bash, so a
change to the build only needs to be made once.

## What it uses

Everything it installs or caches goes under one folder, **J:\plusie** by
default (set `MOUSSE_ANDROID_TOOLS` to change it). Nothing is installed
system-wide and no global setting or PATH is changed; the script sets the
environment for its own process. To get the same environment in a shell,
dot-source `J:\plusie\android-env.ps1`.

| Piece | Where |
| --- | --- |
| JDK 17+ | Android Studio's JBR, else `JAVA_HOME` (`MOUSSE_JAVA_HOME` overrides) |
| Android SDK, NDK 28.2.13676358, platform 36, build-tools 35.0.0, emulator | an existing SDK (`ANDROID_HOME`, `ANDROID_SDK_ROOT` or `%LOCALAPPDATA%\Android\Sdk`); missing packages are added with sdkmanager |
| Rust (version from `ci.yml`, MSVC host, Android targets) | `J:\plusie\rustup`, `J:\plusie\cargo`, using the PC's existing rustup |
| Gradle cache | `J:\plusie\gradle` |
| Emulator (`mousse_api36`, Android 16 x86_64, Play image) | `J:\plusie\avd`, adb serial `emulator-5580` |
| Node and mobile-mcp | `J:\plusie\node`, `J:\plusie\mcp` |
| Release output | `J:\plusie\release\<version>` |

Also needed, and not installed by the script: Git for Windows (for Git Bash),
Visual Studio Build Tools with the C++ workload (the Rust core builds a host
tool), and the Windows Hypervisor Platform feature for a fast emulator.
`setup-env` ends with `emulator -accel-check` to show whether it is on.

## Signing

`build release` reads **J:\plusie\keys\mousse-mobile-upload.properties**
(or the file in `MOUSSE_ANDROID_SIGNING_PROPERTIES`) with `storeFile`,
`storePassword`, `keyAlias` and `keyPassword`. `storeFile` is relative to the
properties file. Keep both outside the repo. Debug builds never see this file.

To move the real upload key from the Mac, copy
`/Volumes/xt1/plusy/keys/mousse-mobile-upload.properties` and the keystore it
names into `J:\plusie\keys` over a private channel. Nothing else changes.

## Phones

`adb` comes from the SDK's platform-tools. USB: enable USB debugging and plug
in. Wireless: on the phone open Developer options > Wireless debugging > Pair
with code, then `adb pair <ip>:<port> <code>` and `adb connect <ip>:<port>`.
With a phone and the emulator both attached, set
`$env:ANDROID_SERIAL = 'emulator-5580'` (or the phone's serial) first.

## mobile-mcp

[mobile-mcp](https://github.com/mobile-next/mobile-mcp) (Apache-2.0) lets an
agent drive the emulator or a phone: list elements, tap, type with the soft
keyboard, take screenshots. `setup-env` installs it to `J:\plusie\mcp`. Its
device id is the AVD name (`mousse_api36`), not the adb serial. It saves files
only under its working folder or `TEMP`, so the config points `TEMP` at
`J:\plusie\tmp`. It sends usage telemetry unless told not to.

To add it to Mousse on this PC, add this server (standard `mcpServers`
shape):

~~~json
{
  "mcpServers": {
    "mobile-mcp": {
      "command": "J:\\plusie\\node\\node.exe",
      "args": ["J:\\plusie\\mcp\\node_modules\\@mobilenext\\mobile-mcp\\lib\\index.js"],
      "env": {
        "ANDROID_HOME": "E:\\softwares\\flutter\\android_sdk",
        "TEMP": "J:\\plusie\\tmp",
        "TMP": "J:\\plusie\\tmp",
        "MOBILEMCP_DISABLE_TELEMETRY": "1",
        "DO_NOT_TRACK": "1"
      }
    }
  }
}
~~~

Boot the emulator and install the app first (`emulator`, then `install`).

## Known limits

- Three Rust core tests fail on a Windows host because the send outbox
  fsyncs a folder by opening it, which Windows does not allow. The app never
  runs on Windows; CI runs these tests on Linux.
- The Rust build folder (`build\cargo`) grows to about 10 GB with debug and
  release builds. `cargo clean --manifest-path core\Cargo.toml --target-dir build\cargo` frees it.
