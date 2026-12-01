# Mousse on phones

Both apps draw from one design system taken from desktop, so a change lands on
Android and iOS together.

## Tokens

`design/mobile-tokens.json` holds colours, spacing, radii, touch sizes and type.
`design/mobile-icons.json` holds the line icons. Run
`python3 scripts/generate-mobile-tokens.py` after changing either; it writes
`MousseTokens.kt` and `MousseTokens.swift`. `--check` fails when the generated
files are stale or a listed text and surface pair misses its contrast target
(4.5:1 for text, 3:1 for large text and controls). The generator tests its own
contrast check before trusting it.

## Icons

There is one icon catalogue and one icon component on each phone. `Icon`
(Compose) and `IconView` (SwiftUI) draw any `MousseIcon`: a line icon from
`MousseIcons` or a provider's logo from `MousseMarks`. Screens never draw their
own glyphs.

- **Line icons** (`design/mobile-icons.json`) are ours, on a 24-unit grid with a
  1.75 round stroke. Paths take full SVG syntax, arcs included. They cover
  effort, access modes, tool steps, file types, computers, connection paths,
  thread states and settings rows, with desktop's meanings.
- **Provider marks** are desktop's logos (`design/provider-icons`, licences in
  its `NOTICE.md`). The generator (`scripts/mobile_svg.py`) turns each SVG into
  native vectors: every path command, fills, fill rules, linear and radial
  gradients with their transforms. One-ink marks follow the text colour, except
  Claude and Anthropic in Claude orange, as on desktop; coloured logos keep
  their colours. Antigravity's blurred colour blobs become soft round radial
  gradients, since the phones have no cheap blur. Gradient transforms are
  folded into plain end points and gradients keep to 5 stops, and Android
  draws each logo once on the CPU at its pixel size and shows it as a bitmap:
  the emulator's GPU crashed drawing them directly.
- **Which icon** (`design/mobile-icon-map.json`): desktop's provider id rules
  (`providerKey`: `claude:work` is Claude, `codex` is OpenAI, an `acp:` entry
  only by its exact registry id, a local server generic), its model maker rules
  (`modelBrand`, for a thread with a model but no provider), file types by
  extension, and the cases that pin them. The generator, the Android unit test
  (`IconMapTest`) and `scripts/check-icons.swift` all check those cases.
- Debug builds show the whole catalogue on the demo route `icons`.

Colours are `[light, dark]`:

- Dark is desktop's default Blacksphere Plus theme: a black canvas, `#111113`
  raised surfaces, `#1C1B1D` bubbles and `#E6E6E6` text.
- Light is desktop's Light theme with the default `#A785C7` accent, run through
  the same accent palette desktop builds (`src/shared/accentPalette.ts`), with
  the accent text deepened where light surfaces need it for contrast.
- Status colours (running, needs you, success, warning, danger) come from
  desktop's `polish.css`.

The accent is used for state, not decoration: the send button's gradient, the
selected model, links and the working indicator. Buttons are neutral by
default; approval choices are always equal, neutral buttons in the order the
computer sent them, and none is chosen in advance.

## Type

Geist and Geist Mono, as on desktop. The files in `assets/fonts` are static
instances (Regular, Medium and SemiBold; Mono Regular) cut with fontTools from
the variable webfonts desktop ships, which come from
[vercel/geist-font](https://github.com/vercel/geist-font) (Geist 1.800, Geist
Mono 1.700). Geist Mono's ligature lookups are detached so code keeps its
spaces. Both are under the SIL Open Font License 1.1, which allows this; the
licence is in `assets/fonts/OFL.txt` and travels with the apps. Sizes are in
sp and Dynamic Type sizes, so they follow the system font scale.

## Components

The components live in one UI library per platform, and new UI is built from
it rather than by restyling platform defaults one by one:

- Android: the `:ui` module in `android/ui`. Its Kotlin package is still
  `work.mousse.mobile`, so screens use it without imports. It holds the tokens,
  the theme (`MousseTheme.kt`), controls (`MousseUi.kt`), top bars
  (`MousseBars.kt`), sheets (`MousseSheets.kt`), list helpers
  (`MousseLists.kt`), lit surfaces (`Specular.kt`), the detail panel
  (`DetailPanel.kt`), the zoomable picture and floating window
  (`PictureWindow.kt`), the dictation bar and mic button (`DictationBar.kt`),
  the copy button and bot faces (`FaceView.kt`), and it
  owns `assets/` (fonts and faces).
- iOS: the `MousseUI` Swift package in `ios/MousseUI` with the same set
  (`MousseStyle.swift`, `Specular.swift`, `MousseLists.swift`,
  `DetailPanel.swift`, `PictureWindow.swift`, `DictationBar.swift`, `CopyButton.swift`,
  `FaceView.swift`). `scripts/build-ios.sh` builds it as its
  own module before the app, and `MousseApp.swift` re-exports it to every app
  file.

That covers icon buttons with a 48dp/44pt target, neutral and primary buttons,
text and search fields, status chips and marks, grouped list surfaces, sheets
with choice rows and notes, empty and error states, skeleton rows, the working
indicator, lit surfaces, the detail panel (its swipe, section tabs, share bars
and tree rows), a zoomable picture, a picture-in-picture window, the emoji
picker (`EmojiPicker.kt`, `EmojiPicker.swift`) and bot faces.
Neither library uses the core's
bindings: the app turns core types into the library's plain data (for example
`BotFace(row:…)` draws the library's `FaceView` from a bot row, and
`threadStatus(activity)` maps the core's words to a `ThreadStatus`).

The debug demo route `components` shows every component in its states, light
and dark ([agent-ui-loop.md](agent-ui-loop.md)). Add a new component there too.

## Lit surfaces

Desktop lights its raised surfaces from directly above (`polish.css` "Specular
lighting" and `specular.css`), and the phone draws the same light natively
(`Specular.kt`, `Specular.swift`) in one pass behind the content:

- the specular ring: a 1dp edge brightest along the top, faint halfway down and
  gone at the bottom, in place of a border (composer, cards, sheets, raised
  pills, grouped lists);
- a radial sheen falling from the top and a hairline glint along the top edge,
  46% wide; the composer's glint runs once from 30% to the middle when it gets
  focus (640 ms), as desktop's chat composer does;
- the filled send button, a circle beside the composer: the accent gradient with
  desktop's top sheen, a light top edge, a dark bottom edge and a soft accent
  glow. Empty, it is a quiet raised circle lit like the field;
- a selected row (a chosen answer, the current model) is a band of light that
  drifts slowly across it;
- the live "Working…" line has a light passing across it.

Light has no glint or sheen, as on desktop: white surfaces with a hairline and
a soft two-layer shadow. The ring, sheen, glint and band colours are tokens.

## Motion

Motion stays small and native. Decorative motion (faces, the band, the shimmer,
the glint) holds still when the system's animations are off (Android's animator
scale 0, iOS Reduce Motion) and under battery saver or Low Power Mode; spinners
and the working dots keep moving under battery saver because they show
progress. Everything stops off screen: a face or shimmer belongs to its row,
and only its drawing changes as it moves, so nothing recomposes per frame.

## Composer and welcome

- **Steps aside for the text.** `Tucked` folds a composer tool's width away while it fades and slides to the end
  (180 ms, ease-out), and back. Only layout and drawing read the animation.
- **The listening wave** follows the microphone, not a timer. `LevelMeter` takes each level the recognizer reports
  (not as state, so nothing recomposes), smooths it each frame (45 ms attack, 160 ms decay, a report fading over
  220 ms), and keeps one bar per 70 ms. The wave redraws on every display frame from a frame clock, scrolling between
  bars, so it moves at 60 or 120 fps with no layout work. On the Mac's Android emulator, listening with words streaming
  in went from 9.9 to 60 fps drawn, with the UI thread at 1.2 ms a frame (p50) and 5.2 ms (p99), from 3.3 and 29.5.
- **The empty thread's mark** is desktop's animated `EmptyThreadLogo` drawn natively from its outline
  (`design/mousse-logo-outline.svg`, generated into `MousseLogo` on both phones): each part traces itself in, the swirl
  sways in desktop's 9 s stop-motion loop, and a liquid rises in the glass as the draft grows (full at 200 characters),
  its surface rolling. It rests after 30 s without typing and holds still when motion is off. Desktop's tilt toward
  the pointer and pour on send are left out.
- **The welcome line** is desktop's: one of three lines for the local time of day (morning 5–11, afternoon 12–17,
  evening 18–22, late night 23–4), picked by the thread's id with desktop's hash, so a thread reads the same on both.
  Desktop doesn't use the person's name, and neither does the phone (`welcome_line` in the core).

## Markdown

Replies are Markdown, parsed by our own small parser (`MarkdownParser.kt` and
`MarkdownParser.swift`, the same rules on both, checked by the same cases):
headings, bold, italic, strikethrough, inline code, links and bare links,
ordered, nested and task lists, quotes (with Markdown inside), tables that
scroll sideways, rules and fenced code. `$$` math and Mermaid blocks show their
source in a labelled code block, as the phone has no renderer for them. Image
markup is left out of the words; the message's pictures and files show under
them (see Pictures and files).

Code blocks have desktop's github-light and github-dark colours from our own
lexer (`CodeHighlight.kt`, `CodeHighlight.swift`), Copy code, and scroll
sideways. As on desktop, blocks over 20,000 characters or 500 lines stay plain,
and a block still streaming in is coloured once it is complete.

Parsing happens off the main thread. The newest replies are parsed ahead of
drawing, and results are kept by text in caches bounded by count and size
(blocks, inline text, code colours), so a row scrolled back or a thread opened
again is never parsed twice. While a reply streams, the last parse stays on
screen until the next one is ready, so it grows without flicker. A short reply
met before the background pass reached it is parsed in place.

## Emoji

The composer's emoji panel sits where the keyboard was: a search field with
backspace, a tab per group (Recent first), and one grid of every group that
scrolls with the tab following. While its search field has focus the keyboard
is up and the panel is just the field and one row of results. Cells are at
least 48dp/44pt and labelled with the emoji's name.

The list is Unicode's `emoji-test.txt` at Emoji 15.1: the fully-qualified
emoji in Unicode's groups and order, without skin-tone or hair variants (as
desktop), each with its name and Emoji version. `scripts/generate-emoji.py`
writes it to `core/src/emoji/emoji.txt` (about 1,900 emoji, 49 KB), which the
core embeds and serves to both phones (`emoji_groups`, `emoji_search`).
Unicode's data is under the Unicode License v3; the notice is in
`assets/licenses/UNICODE-LICENSE.txt` and travels with the apps (Android
packs `assets/`; `scripts/build-ios.sh` copies `assets/licenses` into the
app). CI has no network, so the
generated file is committed and `--check` only proves it is what the script
wrote.

Emoji are drawn with the system font, so each phone shows only what that font
has: Android checks each emoji's glyph once (`Paint.hasGlyph`), and iOS asks
for the Emoji version its release draws (`emoji_version_for_ios`: iOS 17.4
draws 15.1). Recent picks stay on the phone (at most 32, newest first).

## Pictures and files

Threads and bot chats share one component (`Attachments.kt`,
`Attachments.swift`) for everything a message carries, read the way desktop
serves it to another device:

| What | Where it comes from | On the phone |
| --- | --- | --- |
| A thread message's own pictures | `thread.messageImage` | Picture |
| A picture a reply shows by its path | `thread.replyImage` | Picture |
| A file attached to a thread message | no route | Chip: name, size, "Open it on your computer" |
| A bot chat file (owner's attachment, a tool's screenshot, a gallery card's pictures) | `bots.chat.file`, inside the bot's files folder | Picture, or a file chip with Save |
| A picture a bot names by a full path in its files folder | `bots.chat.file` | Picture |
| A picture a bot names by a path anywhere else | refused by desktop | Note: name and why |
| A web picture (`https:`) | never loaded, as on desktop | Link that opens in the browser |
| A `data:` picture | the message itself | Picture |

A picture shows a placeholder while it loads, then at its own shape (at most
260 points, the ratio kept between 1:2 and 2.4:1), decoded at most 1024 pixels
on its longer side; tap it for full screen with pinch and double-tap zoom,
where a sharper decode (2560 pixels) replaces it. A failure says why and taps to
try again. SVG never shows. The core reads pictures (16 MiB at most) and files
(25 MiB) a page at a time over the paired connection, two at a time, and keeps
copies on disk, bounded by count and size (400 files, 96 MiB; least recently
used first). A copy is used when its size and first page still match, or when
the computer can't be reached; forgetting a computer clears them. Decoded
pictures stay in a memory cache bounded by count and size.

Applets and cards other than galleries stay a placeholder that says to open
them on the computer.

## Bot faces

Desktop draws every bot live from its look. The phone does the same, the way
desktop's hybrid face does: the clay body baked per state (the MIT-licensed
Mousse Client's layers from the desktop shader, in `assets/bot-faces`) with the
eyes moving on top. `FaceView.kt` and `FaceView.swift` port desktop's
`FaceMotion` (`facePoses.ts`): blinks every 2.2 to 5 s (sometimes twice), idle
glances, a slow sway and breathing, eyes reading the laptop while working, two
hops when it needs you, a shake when stuck, a floating z when paused, and
desktop's happy hop for 2.5 s after a good run. The chat header, the bots list
and an empty chat's big face move fully; faces beside messages only blink.

A face comes from, in order:

1. the layers for the look and state (the happy pose for a moment after a good
   run), drawn live. A `face.png` that desktop drew of the look
   (`facePicture.key` set) is not fetched: it is the same face, still;
2. any other `face.png` (a custom picture), through the phone's bounded picture
   cache, moving as a whole;
3. a native vector drawing of desktop's still face for the look's colour.

## Icons and launch

Every icon is the Mousse goblet logo from desktop Mousse.
[`design/mousse-logo.svg`](../design/mousse-logo.svg) is a copy of desktop's
`mousse_logo_icon.svg` and is the source for the README header and the iOS app
icon (`AppIcon.png`: the logo on `#15121A`, 1024 px, no alpha). The Android
launcher PNGs and the launch mark came from the MIT-licensed Mousse Client; see
[mousse-client-asset-license.txt](mousse-client-asset-license.txt). Android's
themed (monochrome) icon is drawn from desktop's outline logo. The launch
background is the light canvas, `#F8F5FB`.
