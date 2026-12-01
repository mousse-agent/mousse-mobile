# Test Mousse on real phones

Use an arm64 Android phone and, where available, phones on iOS 15 and the latest
iOS. Use a desktop with an existing long test thread and a working model.
Record the app build, phone OS, desktop engine version and result for each row.

## Install or rebuild

- Android: copy `Mousse.apk` to the phone, open it and allow installs from the
  app opening it if prompted. If Android reports a signature mismatch with a
  debug install, uninstall the debug copy first. This erases its pairings.
- iOS: unzip `Mousse.xcarchive.zip` on the Mac. Plug in a phone covered by
  the provisioning profile, unlock it and trust the Mac. In Xcode, open
  **Window → Devices and Simulators**, select the phone, and add
  `Products/Applications/Mousse.app` from inside the archive. Enable Developer
  Mode in **Settings → Privacy & Security** if prompted. Alternatively, on
  current iOS use `xcrun devicectl device install app --device <device> <Mousse.app>`.
- From the current main checkout, run `scripts/release-android.sh` or
  `scripts/release-ios.sh`. On the release Mac, Android defaults to its
  installed SDK and JDK 17. Android reads the existing upload-key properties
  from `MOUSSE_ANDROID_SIGNING_PROPERTIES` or the Mac keys folder.
  For iOS, set `MOUSSE_IOS_PROFILE` to a local development or ad hoc profile
  path and `MOUSSE_IOS_IDENTITY` to its certificate SHA-1 from
  `security find-identity -v -p codesigning`. Without those settings the iOS
  command makes an unsigned archive.
- Both scripts write to `/Volumes/xt1/plusy/release/<version>/` by default.
  Check each platform's files with `shasum -a 256 -c SHA256SUMS.android` or
  `shasum -a 256 -c SHA256SUMS.ios` in that folder. Set the app version and
  build in `version.properties` and increase the build for each new upload.

Android uses Internet and network-state access for connections, the camera
for QR codes, the microphone for dictation with the phone's own speech
recognizer and AndroidX's app-only receiver permission. The photo picker
grants access to selected pictures. Android blocks platform cleartext
traffic. Direct pairing uses the Rust engine's encrypted transport over raw
TCP, and remote routes use secure WebSockets. No platform cleartext exception
is needed.

## Check on each phone

- **QR:** Open the in-app scanner and accept camera access. Scan the desktop QR
  and approve on the desktop if prompted. The computer should appear online.
- **Wi-Fi only:** Turn off mobile data and remote routes, leave both devices
  on the same Wi-Fi and pair with a fresh LAN invitation. On iOS allow Local
  Network access. The computer should pair and its threads should open
  without internet access.
- **Link and code:** Open a fresh pairing link, enter the desktop's six-digit
  code, and finish pairing. The correct computer should appear.
- **Pair with IP:** This build pins engine 1.3 and cannot complete this flow.
  When a build includes engine 1.4, enter the desktop IP, port and code, then
  approve on the desktop. The phone should show Waiting for Allow, then connect.
- **Wi-Fi and mobile data:** With a remote route available, open a thread,
  turn off Wi-Fi, then turn it back on. The same thread should recover in
  five seconds on mobile data and return to LAN without repeating a send.
- **Lock and unlock:** Lock the phone while a thread is open. Unlock and return
  to Mousse. The thread should reconnect and catch up.
- **Cloudflare tunnel:** Force the tunnel route with the phone off the LAN.
  Pair using its invitation, reopen the app and open a thread.
- **Own relay:** Repeat with a self-hosted relay and its invitation. The
  computer should reconnect and the thread should open.
- **Relay to direct:** Paired with the own relay's invitation, on the same
  Wi-Fi as the computer, with Settings › Reach › Same Wi-Fi or network on at
  the computer. Connection and speed should say Relay, then within a few
  seconds Direct (same Wi-Fi) and "found the computer directly". Leave the
  Wi-Fi: it should say Relay again at once and the thread should stay open.
  With the computer's LAN switch off it should say why direct is not used.
- **Mousse Plus relay:** Repeat with a host that has production Plus enabled
  and no other reachable route. The thread should open after a cold start.
  Production Plus still needs this check.
- **Lists:** Open the computers and threads lists, then create a thread on
  desktop. The phone should show the right computers and one new thread row.
- **Large thread:** Open a thread with over 200 messages and tap Load earlier
  messages. Recent messages should appear first and the earlier page should
  add messages without duplicates.
- **Live model:** Send a prompt that produces a few paragraphs. The reply
  should grow on the phone and settle as a single reply.
- **Text and photos:** Send text with pictures chosen in the native photo
  picker. The desktop should receive one message with the selected photos.
- **Pictures and files in chats:** In a bot chat, check a picture the bot names
  by its path in its files folder, a web picture (a link), a picture you
  attached, a file chip (Save it and open it), and full screen with pinch zoom.
  In a thread, check a picture you sent and one a reply shows by its path.
  Turn the computer off: pictures seen before still show.
- **Interrupted upload:** Cut the connection during a large photo upload and
  restore it. The upload should resume and deliver the message once.
- **Bots:** Share a bot with the phone on desktop. Open Bots, tap the bot and
  send a message. The list and chat should show its face and the chat should
  show the reply.
- **Question and approval:** Trigger a model question and a tool approval,
  answer the question and resolve the approval from the phone. The desktop run
  should receive each choice and continue or stop according to it.
- **Bot asks, questions and held actions:** In a shared bot's chat, have the
  bot ask a question, ask for a permission and hold an action. Answer the
  question on the phone; the bot should continue. Send one held action and
  say Not now to another; the desktop should show each as sent or not sent.
  Answer a card on the desktop first; the phone card should settle without
  the phone sending anything. With the phone below Full access, a permission
  ask should show the computer's reason instead of Allow.
- **Turn outcomes:** Stop a running turn and make one fail at the provider.
  The phone should show Stopped and the provider error (with its reference)
  where the desktop shows them.
- **Copy:** Copy a whole reply and a code block. Each button should show
  Copied with a check for two seconds, and the clipboard should hold the
  full text.
- **Removed phone:** Remove the phone on the desktop. The phone should say the
  computer removed it. Forget the computer on the phone, pair again, and
  open a thread.
- **Stop, Steer and model picker:** Pick a model and start a long reply. Send a
  steer message while it runs, then stop it. The selected model should run,
  the steer should reach the run and Stop should end it.
- **Workspace files:** Open a shared workspace, preview a file and download
  it. The preview should open and the download should match the desktop file.

## Send timing

With a release build, record the phone and desktop together at 60 fps if
possible. Send a unique short line with the chat already open. Count frames
from the tap to the row marked Sending, to Sent or Failed, to the copy in
the desktop transcript, and to the first reply text on the phone. Note
whether the computer was already Connected, and whether the desktop was
running a turn. Repeat for text and a photo, for a bot chat, and on a small
thread and a thread with about 11,000 messages. Repeat on each forced route
above, recording which routes were actually reachable. Try a cut after the
desktop shows the message, then use Retry. The desktop should still have
one copy of the message.

On an Android test device, the optional timing trace is enabled with
`adb shell setprop log.tag.MousseSend DEBUG` and read with
`adb logcat -v monotonic -s MousseSend:D`. Restore the default with
`adb shell setprop log.tag.MousseSend INFO`. On Simulator, launch with
`SIMCTL_CHILD_MOUSSE_MOBILE_SEND_TRACE=1` using `simctl launch --console`.
The trace includes local outbox preparation, session wait, call dispatch,
reply and the transcript display. It omits request IDs and message content.

## Store uploads later

- Review the third-party notices for the exact source revision in the build.
  Include the applicable notices with the release.

- Google Play needs a Play Console app for `work.mousse.mobile`, Play App
  Signing and the registered upload certificate. Upload the signed
  `Mousse.aab` to the selected testing track when ready. A Play build can
  replace the sideloaded APK only when both carry the same app-signing key.
- TestFlight needs the registered `work.mousse.mobile` bundle ID, a matching
  App Store Connect app, an Apple Distribution identity and an App Store
  provisioning profile. Use that profile and identity to build the upload
  IPA, then validate the app and its store assets before uploading.
