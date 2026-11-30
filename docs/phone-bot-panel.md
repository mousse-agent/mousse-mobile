# The bot panel on the phone

On desktop a bot chat shows what the bot is doing, its browser, its usage and its setup, mostly by clicking small
text (the presence line, a thread chip, the face). The phone had none of it. This is what desktop has, what a paired
phone may read and change, and how the phone shows it.

Desktop paths below are in [mousse-agent/mousse](https://github.com/mousse-agent/mousse) at `ef8ce56`.

## 1. What desktop has

| Area | Desktop | Data |
|---|---|---|
| Header | `src/renderer/components/bots/BotChatView.tsx:1278-1303`: face (toggles Agent settings), activity sticker (`BotPresence.tsx:152`), name, presence line that opens the work list (`BotPresence.tsx:169-239`), checklist (`BotTasksButton.tsx`), model button ringed by usage (`BotModelButton.tsx`, `botUsageRing.ts`), menu (`BotMenu.tsx`) | `BotSummary` (`src/shared/bots/personal/chat.ts:199-272`) |
| Status line by the typing dots | The bot's own words before a tool step, at most 280 characters (`src/mms/bots/activity/statusLine.ts`) | `bots.activity` `status` |
| Side panel | Browser, Terminal, Files, Agent settings (`BotSidePanel.tsx:38-45`) | |
| About | `BotAboutPanel.tsx:468-607`: face, model, context and cache, instructions, Can use, automations, reminders, memory, runs on, devices; Pause and Delete | `bots.get` → `BotDetail` (`chat.ts:459-499`) |
| Settings | name and look (`bots.update`), description, models per level Talk/Light/Medium/Hard/Images with effort (`BotRunsOn.tsx`, `definition.ts:139-166`), Can use (`BotPermissionItem`, `chat.ts:386-410`), schedules (`BotRunItem`), reminders, memory (`BotMemoryDialog.tsx`), devices (`BotDevices.tsx`), paused | `bots.model.*`, `bots.permissions.*`, `bots.schedules.*`, `bots.reminders.*`, `bots.memory.*`, `bots.personal.pause/resume` |
| Limits | Provider usage left, ringed on the model button (`talkUsage.ts`; paused "until …" when hit); context window and cache (About); a week's turns and tokens per turn; per-run budget lines in Can use (`manifest.ts:691-702`); images 20 a day (`definition.ts:199-203`); bot-to-bot messages 6 in a row (`botMessages.ts:21`, shown as "Bots paused · N waiting"); schedules at most once a minute, 1,000 per bot (`botJobs.ts`); watchers 60 min, 6 h at most (`watchers.ts`); MCP calls alone 20 an hour, 100 a day (`definition.ts:557`). Subagents of a bot have no count or depth cap. | `BotStreamRow.talk` (`BotStreamSources.ts:80`), `BotDetail.usage`, `.context` |
| Browser picture-in-picture | `BotBrowserPreview` (`BotBrowser.tsx:117-163`): a draggable, view-only small window while the browser works; Expand opens the interactive pane (`WatchedBrowserPane.tsx`). Frames are CDP screencast JPEGs (`src/browser-worker/observation/screencast.ts`), 480 px at 5 a second for the preview. Taking over needs a hold (`bots.browser.hold`/`send`). Bots don't hand sign-in over with `browser_request_human`: a page that needs the person shows `problem.kind = needs-you` and the bot asks in its reply. | `WatchedBrowserView`, `WatchedBrowserUpdate` (`src/shared/browser/watched.ts:140-216`) |
| What it's working on | Work list (`BotPresence.tsx:210-237`): `work[]` with status, held reason, model and running subagents (`chat.ts:358-383`), background watchers, threads it started with status (`chat.ts:315-324`), grouped going / recent; a row opens the thread. `mousse://thread/<id>` (or `<node>:<id>`) in text is a chip with live title and status (`threadLink.ts`, `chatLinks.ts:181-214`). Checklist (`tasks[]`), chain hold, asks, questions and held actions. Children nest through `lineage.parentThreadId`, read with `subagents.list` (`src/mms/protocol/handlers.ts:3949`). | `BotSummary.work/threads/watchers/tasks/chainHold` |

Open items (`BotItem`, `items.ts`) live only in the bot's memory; no desktop screen shows them, so the phone doesn't
either.

## 2. What a paired phone may read and change

A phone sees bots only once **Use my bots on this phone** is saved on the desktop (`SendLinkParts.tsx:63-80`); before
that its level is Off. Its bot level is Use by default (`nodePolicy.ts:64`) and Full when the owner raises it in
Settings → Devices. Every call is checked on the desktop again (`RemoteBots.ts:841-855`).

| What | Route | Level | Phone |
|---|---|---|---|
| Status line, work, threads it started, checklist, watchers, chain hold, usage left | the bot row on `bridge.bot.open` (snapshot and `bots.changed`), with `talk` | Use | **Read, live** |
| Child threads of a thread | `routed.subagents.list {threadId}` | thread view | **Read** when a row is opened |
| Open a linked or child thread | `routed.stream.open {kind:"thread"}` by id | thread view | **Read**; a bot's own work subagents are `botOwned` and refused |
| Can use, schedules, reminders, a week's usage, context | `bots.get` | Use | **Read** |
| Models per level | `bots.model.get` | Full | **Read** at Full; at Use the row says Full is needed |
| Pause, Resume | `bots.personal.pause/resume` | Full | **Change** at Full |
| Stop one piece of work | `bots.work.stop {workId}` | Use | **Change** |
| Live browser | `mousse.botview` stream: `{t:"watch",botId,watchId,width,fps}` → `view`, then `update` + `part` frames; renew every 5 s (`RemoteBotBrowsers.ts`) | Use | **Read**, view only |
| Take over the browser | `bots.browser.hold/send` | Full | Not built: inputs are not once-only (no request ledger, `RemoteBots.ts:474`), so a resend could click twice |
| Models, Can use, schedules, reminders, memory, devices, name and look | `bots.model.setSlots`, `bots.permissions.set`, `bots.schedules.remove`, `bots.reminders.cancel`, `bots.memory.*`, `bots.devices.set`, `bots.update` | Full | Read only here, "Change on your computer". The routes exist; the phone forms are later work |

### Missing on desktop or in mousse-net

1. **Bot files:** no route lists a bot's files folder; `bots.chat.file` reads a known path only. Needed:
   `bots.files.list {botId}` (Use) → `{files:[{path,name,mime,size,modifiedAt}], total}`.
2. **Account usage:** `usage.history` is kept from phones on purpose (`src/shared/bridge/routed.ts:1426`). The phone
   shows the bot's own usage only. Needed for a Usage tab: a routed `usage.summary` (view) →
   `{providers:[{provider,limits:[{label,left,resetsAt}],readAt}]}`, the same shape as `talk`.
3. **A bot's own subagent threads:** listed by title in `work[].subagents`, but their threads are `botOwned`, so a
   phone can't open them. Needed: `childThreadId` in each `work[].subagents` row and those threads readable at Use.
4. **Browser input for phones:** `bots.browser.send` needs a client request id kept in the desktop's request ledger
   (as `bots.chat.send` has) before a phone may click or type.
5. **Spec:** mousse-net `spec/app-session.md` documents only the bot feed, chat open, `chat.send` and `chat.file`.
   It should add `bots.get`, `bots.work.stop`, `bots.personal.pause/resume`, `routed.subagents.list`, the `talk` row and
   the `mousse.botview` stream, with vectors.
6. **Threads on the person's other computers:** a link names them by the desktop's node id (`nod_…`), which is
   random (`newId('node')`) and which no paired computer tells a phone, so the phone can't tell which of its computers
   it is. Needed: `net.info` to carry the desktop's own `node`, and the bot row's `lives.node` for remote bots.

## 3. The design

### Opening it

- **Top bar:** the bot's face, name and status line are one button (the whole title area, at least 48 dp tall), as
  in WhatsApp. An info button at the right does the same.
- **Swipe:** a swipe to the left that starts anywhere on the conversation slides the panel in under the finger; a
  swipe to the right on the panel, the panel's back button or system Back closes it.
- **Why not an edge swipe:** with Android's gesture navigation both screen edges are system Back, so a swipe from the
  right edge would fight it; Android lets an app take back only 200 dp of an edge. A swipe from anywhere is also easier
  to hit. So the chat and the panel behave as two pages side by side.
- **Not fighting the content:** anything that scrolls sideways (code blocks, tables) takes the swipe first, and an
  up-or-down drag stays a scroll. On Android the panel's drag starts only after a child that scrolls has not claimed
  the touch; on iPhone the panel is a pushed page (so the system's edge swipe and Back close it), opened by a left
  swipe the recognizer refuses inside a view that scrolls sideways.
- **Reusable:** the swipe, the sliding page, the section switcher, share bars and tree rows are one detail-panel
  component in the UI library (`android/ui/.../DetailPanel.kt`, `ios/MousseUI/.../DetailPanel.swift`), so a thread's
  info (model, project, computer, child threads) uses it next. The zoomable picture and the floating window are
  library components too (`PictureWindow.kt`, `PictureWindow.swift`).

### Sections, most useful first

1. **Now:** the status line, each piece of work with its state and time and a Stop, the threads the bot started
   (going first) with their state, each a full-width row that opens the thread; a row's children load when it is
   expanded, indented, down to any depth (the indent stops growing after 4). Waiting asks show a jump to the chat;
   the checklist and background commands follow.
2. **Browser:** a live picture of the bot's browser, view only, pinch to zoom; the tab's title and address; "Needs
   you" when the page wants a sign-in. **Keep watching** pops it into a small floating window over the chat that can
   be dragged to any corner and tapped to come back; it watches 2 pictures a second at 480 px to save data, the full
   view 5 at up to 1280 px.
3. **Limits:** usage left of the provider the bot talks on, one bar per limit with when it resets; the spend budget
   left; context used of the window. A week's turns and tokens are numbers, not bars.
4. **Settings:** models per level (Full), Can use with each switch's state, Pause or Resume (Full). The rest reads
   "Change on your computer".
5. **About:** the face large and moving, name, description, schedules, reminders; files say "On your computer".

### Links

A thread link in a message opens that thread on the phone over the chat; Back returns to the chat. Each linked
thread is also a full-width row under the message (at least 48 dp), with its title and, for a thread the bot
started, its state, because a link inside text is too small to tap. A link to a thread on another of the person's
computers (`mousse://thread/<node>:<id>`) says it can't open on the phone yet (gap 6).

### Where things live

- Rust core: `links.rs` (one link parser, as desktop's), `bot_panel.rs` (the panel's projection of the bot row,
  `bots.get`, child threads, pause/resume, stop) and `bot_browser.rs` (the live view: one frame in memory at a time).
- UI library (no core types): `DetailPanel` and `PictureWindow`, shown in the `components/panel` gallery.
- App: `ThreadLinks`, `BotPanel` and `BrowserView` (which turns the core's browser view into the library's window), on
  Android in Kotlin and on iOS in Swift.
- Demo mode: `studio/bot/b-plusie` has work, nested child threads, usage, settings and a browser that plays three
  frames; the walk opens each section, the mini player, a thread link and records the swipe.
