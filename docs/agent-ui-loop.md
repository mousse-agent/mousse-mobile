# See and drive the app (agent UI loop)

One command builds the debug app, starts a headless Android emulator or iPhone simulator, walks every
main screen and saves screenshots plus short recordings of the animated parts. No paired computer is
needed: the debug build has a **demo mode** that feeds the real screens from
[`fixtures/demo/demo.json`](../fixtures/demo/demo.json).

The loop is driven by [mobile-mcp](https://github.com/mobile-next/mobile-mcp) (Apache-2.0), the
same MCP server agents use to tap, type, swipe and take screenshots on emulators, simulators and real
phones. It is a dev tool only and nothing from it ships in the app.

## Run it (on the Mac)

```bash
scripts/ui-loop.sh android                  # every screen, light and dark
scripts/ui-loop.sh ios                      # the iPhone simulator (see below)
scripts/ui-loop.sh android --only 'bot|thread-markdown' --themes dark
scripts/ui-loop.sh android --font 1.6       # large text
scripts/ui-loop.sh android --no-build       # reuse the installed build
scripts/ui-loop.sh android --device <id>    # a phone, or an emulator that is already running
scripts/ui-loop.sh android --paired         # the real app on its real data: one screenshot of home
```

It writes `build/ui-loop/<platform>/<screen>__<theme>.png`, the `*.mp4` recordings and an
`index.html` contact sheet, and prints how long the build and the walk took. The emulator
(`mousse-ui-loop`, adb `emulator-5580`) keeps running afterwards so the next run and an agent's
mobile-mcp session start at once. Stop it with `adb -s emulator-5580 emu kill`.

On iOS the script keeps its own simulator (`Mousse UI loop`) in a device set under
`/Volumes/xt1/plusy/simulators`, so nothing lands in the home folder. mobile-mcp only sees the
default device set, so that simulator is driven with `xcrun simctl`: launch, screenshots and
recordings work, and the screens that need a tap or typing are skipped and listed. To walk those too,
pass `--device <udid>` of a simulator in the default set, which mobile-mcp drives.

On the current Mac the device set on `/Volumes/xt1` doesn't work yet: macOS refuses
CoreSimulatorService writes to that USB disk ("Operation not permitted" in
`~/Library/Logs/CoreSimulator/CoreSimulator.log`), so creating the simulator fails. Either allow
CoreSimulatorService to use removable volumes (System Settings, Privacy & Security), or use a
simulator in the default set with `--device <udid>`.

Copy the results to the Windows PC (from Windows):

```powershell
pwsh scripts/ui-loop-pull.ps1 -Repo /Volumes/xt1/plusy/mousse-mobile-ui-loop
```

One-time setup on the Mac, all under `/Volumes/xt1/plusy/tools`:

```bash
npm_config_cache=/Volumes/xt1/plusy/tools/npm-cache \
  npm install --prefix /Volumes/xt1/plusy/tools/mobile-mcp @mobilenext/mobile-mcp@1.0.21
```

The script also needs the Android SDK with an `android-35` `google_apis` system image, the NDK, Xcode,
and Node 20 or later. AVDs live in `ANDROID_AVD_HOME` (default `/Volumes/xt1/plusy/avd`).

## Demo mode

Debug builds only. Android adds a `DemoActivity` from the `debug` source set; iOS compiles
`ios/Demo/` only for `MOUSSE_IOS_DEMO=1 scripts/build-ios.sh --debug-simulator`. Both open the real
screens through fake core objects (`CoreObjects` in `android/.../CoreObjects.kt` and
`ios/CoreObjects.swift`), so sending, answering, stopping and picking a model all react, and nothing
talks to the network.

Open it by hand:

```bash
adb shell am start -n work.mousse.mobile/.DemoActivity --es route home/bots --es theme dark
xcrun simctl launch <udid> work.mousse.mobile -demo 1 -route studio/bot/b-plusie -theme dark
```

Through mobile-mcp, launch the app with arguments `demo=1`, `route=…`, `theme=…` on Android, or
`-demo 1 -route … -theme …` on iOS.

| Extra | Values |
|---|---|
| `route` | `icons` (every line icon and provider mark with its name; `icons/marks` and `icons/lines` show one half each), `components` (the UI library's gallery), `components/<section>` (one of `buttons`, `icons`, `fields`, `status`, `lists`, `states`, `progress`, `surfaces`, `composer`, `suggestions`, `emoji`, `dictation`, `sheet`, `panel`, `faces`, `type`, `home`, `messages`; `sheet` opens the sheet), `home`, `home/bots`, `home/usage`, `home/archived`, `home/select`, `home/filter/<unread\|needs\|working>`, `home/project/<project>`, `new`, `new/<project>`, `settings`, `settings/<computer>`, `pairing`, `pairing/invite`, `pairing/code`, `pairing/wrong-code`, `pairing/waiting`, `pairing/paired`, `pairing/failed`, `<computer>/thread/<id>`, `<computer>/bot/<id>`, `<computer>/bot/<id>/<now\|browser\|limits\|settings\|about>` (the bot's panel open there), `<computer>/bot/<id>/mini` (its browser's small window), `<computer>/thread/<id>/actions/<state>` and `<computer>/bot/<id>/actions/<state>` (a chat with a message action under way on its newest messages: `select`, `select2`, `reply`, `quote`, `text` for Select text, `speak` for the Read aloud bar, `react` for a bot message's quick reactions) |
| `theme` | `light`, `dark` (default: the system's) |
| `font` | text scale, such as `1.6` |
| `world` | `empty` for no paired computers (the home's empty state) |
| `dictation` | `os` to dictate with the phone's own recognizer; by default a fake hears "Can you check the release notes" a word at a time |

Computers in the fixture: `studio` (online, many threads, bots, files), `laptop` (online, a project it shares
with `studio`), `nas` (offline, shown from its saved copy) and `old` (update needed). The home's records
(`home` in the fixture) are in desktop's own shapes and go through the core's real merge
(`mobile_home_preview`); times written `@-5m` are relative to now.

The `components` route is the UI library's gallery (`ComponentGallery.kt` in the debug source set,
`ios/Demo/ComponentGallery.swift`): every component in its states, grouped by section, with no core
behind it. A new library component gets a place there.

## Add a screen or a state

1. Add the data to `fixtures/demo/demo.json`, for example a conversation under `conversations` and a row
   for it in `threadLists.studio`. Both platforms read the same file.
2. If the screen is new, open it through `LocalCoreObjects` (Android) or `\.coreObjects` (iOS)
   instead of the core's constructors, and add a route in `DemoActivity.kt` and `DemoRoot.swift`.
3. Add it to `scripts/ui-loop/plan.mjs`: a name, a route and any steps (tap, type, swipe, record).

## Use it from an agent thread

Add mobile-mcp as an MCP server for the threads or bots that should drive the app (Mousse Settings,
MCP servers). On the Mac:

```json
{
  "mcpServers": {
    "mobile-mcp": {
      "command": "/opt/homebrew/bin/node",
      "args": ["/Volumes/xt1/plusy/tools/mobile-mcp/node_modules/@mobilenext/mobile-mcp/lib/index.js"],
      "env": {
        "MOBILEMCP_DISABLE_TELEMETRY": "1",
        "MOBILECLI_HOME": "/Volumes/xt1/plusy/tools/mobilecli-home",
        "ANDROID_HOME": "/Users/avarniclabs/Library/Android/sdk",
        "PATH": "/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
      }
    }
  }
}
```

Then: `mobile_list_available_devices` (emulators are named by AVD, simulators by UDID, phones by adb
serial), `mobile_launch_app` with `work.mousse.mobile` and the demo arguments,
`mobile_list_elements_on_screen`, `mobile_click_on_screen_at_coordinates` with an element `ref`,
`mobile_type_keys`, `mobile_take_screenshot`, and `mobile_start_screen_recording` /
`mobile_stop_screen_recording`. mobile-mcp only writes files under the system temp folder and the
folder it was started in.

## A real Android phone

Turn on USB debugging (or Wireless debugging, then `adb pair` and `adb connect`), check it shows in
`adb devices`, then:

```bash
scripts/ui-loop.sh android --device <adb serial>             # demo mode
scripts/ui-loop.sh android --device <adb serial> --paired     # the real app and its pairings
```

This installs the debug app on the phone. Demo mode changes the theme inside the app only, never the
phone's settings.

## Rule for UI pull requests

Every pull request that changes how the app looks attaches the loop's screenshots for the screens it
touches, in light and dark, and the author opens and looks at them before asking for a merge.

## What still needs a real phone

The emulator and simulator show layout, theme, text scale, the soft keyboard over the composer and
animations. They don't show real performance and frame drops, the phone's own keyboard and
autocorrect, system bars and cut-outs of a specific phone, haptics, the camera QR scan, push and
background behaviour, or real networking. Check those on a phone.

## Licences

mobile-mcp is Apache-2.0. It runs a helper binary, mobilecli, which is under the Functional Source
License 1.1 (it becomes Apache-2.0 two years after each release). Both stay on the dev machine and are
never linked into the app. mobile-mcp's telemetry is off in the walk script and in the config above.
