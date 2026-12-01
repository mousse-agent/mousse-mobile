// The screens the UI loop visits in demo mode. route and world are demo-mode launch extras
// (docs/agent-ui-loop.md); steps run after launch; each screen ends with a screenshot.
// Step kinds: tap (regex on text or label), type, wait (ms), swipe (up|down|left|right),
// back, shot (extra screenshot suffix), record { name, seconds, steps }.
// A swipe moves a list about a fifth of a screen, so the gallery takes a shot every three.
const galleryPages = Array.from({ length: 10 }, (_, page) =>
  [{ shot: String(page + 1) }, { swipe: "up" }, { swipe: "up" }, { swipe: "up" }]).flat();

export const plan = [
  // The UI library's gallery: every component in its states, top to bottom. The faces and the sheet also have their
  // own route, so a walk that can't swipe (iOS through simctl) still sees the parts that move or need a tap.
  { name: "components", route: "components", steps: galleryPages },
  { name: "components-faces", route: "components/faces" },
  { name: "components-sheet", route: "components/sheet" },
  { name: "components-suggestions", route: "components/suggestions" },
  { name: "components-composer", route: "components/composer" },
  { name: "components-emoji", route: "components/emoji" },
  { name: "components-messages", route: "components/messages" },
  { name: "components-home", route: "components/home", steps: [{ shot: "1" }, { swipe: "up" }, { swipe: "up" }, { swipe: "up" }] },
  // The icon catalogue: provider marks (with their sizes and id mapping), then the line icons over two screens.
  { name: "icons-marks", route: "icons/marks", steps: [{ shot: "1" }, { swipe: "up" }, { swipe: "up" }, { swipe: "up" }] },
  { name: "icons-lines", route: "icons/lines", steps: galleryPages.slice(0, 8) },
  // Dictation's parts, then the live demo listening on the fake source (it hears a sentence a word at a time).
  { name: "components-dictation", route: "components/dictation", steps: [{ shot: "idle" }, { tap: "^Dictate$", settle: 2000 }] },
  { name: "home", route: "home", steps: [{ record: { name: "working", seconds: 3 } }] },
  { name: "home-project", route: "home/project/mousse-mobile" },
  { name: "home-unread", route: "home/filter/unread" },
  { name: "home-select", route: "home/select" },
  { name: "home-search", route: "home", themes: ["dark"], steps: [{ tap: "^Search threads and bots$", settle: 1000 }, { type: "pl" }] },
  { name: "home-archived", route: "home/archived" },
  { name: "home-empty", route: "home", world: "empty" },
  { name: "bots", route: "home/bots" },
  { name: "usage", route: "home/usage", steps: [{ wait: 900 }] },
  { name: "new-thread", route: "new" },
  { name: "new-thread-where", route: "new/mousse-mobile" },
  { name: "new-thread-open", route: "new", themes: ["dark"], steps: [{ tap: "^dashboard$", settle: 1500 }] },
  { name: "settings", route: "settings" },
  { name: "settings-computer", route: "settings/studio" },
  { name: "settings-offline", route: "settings/nas" },
  { name: "pairing", route: "pairing" },
  { name: "pairing-invite", route: "pairing/invite" },
  { name: "pairing-code", route: "pairing/code" },
  { name: "pairing-wrong-code", route: "pairing/wrong-code" },
  { name: "pairing-waiting", route: "pairing/waiting" },
  { name: "pairing-failed", route: "pairing/failed" },
  { name: "thread-markdown", route: "studio/thread/t-markdown", steps: [{ shot: "latest" }, { swipe: "down" }] },
  // mousse:// links as chips (MessageLinks.kt): every kind in one reply, a hidden thread opening over it, a thread
  // the phone can't read saying why, and a bot mention opening its chat.
  {
    name: "thread-links", route: "studio/thread/t-links",
    steps: [
      { wait: 900 }, { shot: "chips" },
      { tap: "^Release 0.1.3 test build", settle: 1500 }, { shot: "opened" }, { back: true },
      { tap: "^Plusie.s run", settle: 1000 }, { shot: "cant-open" }, { back: true },
      { tap: "^Plusie$", settle: 1500 },
    ],
  },
  {
    name: "thread-running", route: "studio/thread/t-running",
    steps: [{ record: { name: "working", seconds: 3 } }],
  },
  { name: "thread-question", route: "studio/thread/t-question" },
  { name: "thread-approval", route: "studio/thread/t-approval" },
  { name: "thread-failed", route: "studio/thread/t-failed" },
  { name: "thread-stopped", route: "studio/thread/t-stopped" },
  // A new thread: the animated mark drawing itself in, the welcome line and the thread's controls inline.
  { name: "thread-empty", route: "studio/thread/t-empty", steps: [{ record: { name: "welcome", seconds: 4 } }] },
  { name: "welcome-model", route: "studio/thread/t-empty", steps: [{ tap: "^Model, ", settle: 1000 }] },
  // Rows Mousse, a bot and another agent wrote with the user's role: quiet notice lines and labelled bubbles, never
  // the person's own; then the command's output opened in place. Its title-bar controls show the model's default effort.
  { name: "thread-notices", route: "studio/thread/t-notices" },
  { name: "thread-notice-open", route: "studio/thread/t-notices", steps: [{ tap: "^Notice from Mousse: Command", settle: 1000 }] },
  { name: "thread-long", route: "studio/thread/t-long" },
  // Message actions (docs/agent-ui-loop.md): the selection bar with one and several messages, the reply bar in the
  // composer, a reply's quote in the transcript, Select text and the Read aloud bar; then a swipe to the right that
  // starts a reply.
  { name: "message-select", route: "studio/bot/b-plusie/actions/select" },
  { name: "message-select-several", route: "studio/thread/t-markdown/actions/select2" },
  { name: "message-reply", route: "studio/bot/b-plusie/actions/reply" },
  { name: "message-reply-quote", route: "studio/thread/t-markdown/actions/quote" },
  { name: "message-select-text", route: "studio/thread/t-markdown/actions/text" },
  { name: "message-read-aloud", route: "studio/thread/t-markdown/actions/speak" },
  // Bot chat reactions: the quick reactions over a selected bot message (yours lit), and the reaction under it.
  { name: "message-reactions", route: "studio/bot/b-plusie/actions/react" },
  { name: "message-reaction-chips", route: "studio/bot/b-plusie" },
  {
    name: "message-swipe-reply", route: "studio/thread/t-markdown", themes: ["dark"],
    steps: [{ record: { name: "swipe", seconds: 4, steps: [{ swipe: "right" }, { wait: 1200 }] } }],
  },
  { name: "thread-loading", route: "laptop/thread/t-loading" },
  { name: "thread-offline", route: "studio/thread/t-offline" },
  { name: "thread-files", route: "studio/thread/t-files", settle: 1800 },
  // The one-line composer: idle, focused with the keyboard, then typing, when emoji and the mic step aside.
  { name: "composer-idle", route: "studio/thread/t-markdown" },
  {
    name: "composer-keyboard", route: "studio/thread/t-markdown",
    steps: [{ tap: "^Message$", settle: 1200 }, { shot: "focused" }, { record: { name: "tuck", seconds: 3, steps: [{ type: "Looks good, ship it" }] } }],
  },
  // The title bar's controls: the sheet, then each section open.
  { name: "controls", route: "studio/thread/t-markdown", steps: [{ tap: "^Thread controls", settle: 1200 }] },
  { name: "controls-model", route: "studio/thread/t-markdown", steps: [{ tap: "^Thread controls", settle: 1200 }, { tap: "^Model, ", settle: 900 }] },
  { name: "controls-effort", route: "studio/thread/t-markdown", steps: [{ tap: "^Thread controls", settle: 1200 }, { tap: "^Effort, ", settle: 900 }] },
  { name: "controls-access", route: "studio/thread/t-markdown", steps: [{ tap: "^Thread controls", settle: 1200 }, { tap: "^Access, ", settle: 900 }] },
  { name: "slash-list", route: "studio/thread/t-markdown", steps: [{ tap: "^Message$", settle: 1200 }, { type: "/" }, { wait: 600 }] },
  { name: "slash-filter", route: "studio/thread/t-markdown", steps: [{ tap: "^Message$", settle: 1200 }, { type: "/st" }, { wait: 600 }] },
  { name: "slash-skills", route: "studio/thread/t-markdown", steps: [{ tap: "^Message$", settle: 1200 }, { type: "check this /" }, { wait: 600 }] },
  { name: "slash-hint", route: "studio/thread/t-running", steps: [{ tap: "^Message$", settle: 1200 }, { type: "/ste" }, { wait: 600 }, { tap: "^/steer", settle: 1000 }] },
  { name: "mention", route: "studio/thread/t-markdown", steps: [{ tap: "^Message$", settle: 1200 }, { type: "@" }, { wait: 900 }] },
  { name: "attach", route: "studio/thread/t-markdown", steps: [{ tap: "^Attach$", settle: 1500 }] },
  { name: "attach-refused", route: "laptop/thread/t-markdown", steps: [{ tap: "^Attach$", settle: 1500 }] },
  { name: "composer-stop", route: "studio/thread/t-running" },
  // The composer's emoji panel in the keyboard's place, then its search with the keyboard under a short panel.
  { name: "composer-emoji", route: "studio/thread/t-markdown", steps: [{ tap: "^Emoji$", settle: 1500 }, { shot: "panel" }, { tap: "^Search emoji$", settle: 1200 }, { type: "fire" }] },
  // Dictation in the composer on the demo's fake recognizer: the words stream in, then Done keeps them.
  { name: "composer-listening", route: "studio/thread/t-markdown", steps: [{ tap: "^Dictate$", settle: 2000 }, { shot: "listening" }, { record: { name: "wave", seconds: 3 } }, { tap: "^Done$", settle: 1500 }] },
  // A bot chat's `@`: the owner's other bots, to tag as desktop does.
  { name: "bot-mention", route: "studio/bot/b-plusie", steps: [{ tap: "^Message Plusie$", settle: 1200 }, { type: "ask @" }, { wait: 800 }] },
  { name: "files", route: "studio/thread/t-markdown", steps: [{ tap: "^Files$", settle: 1000 }] },
  { name: "file-text", route: "studio/thread/t-markdown", steps: [{ tap: "^Files$", settle: 1000 }, { tap: "^README\\.md$", settle: 1000 }] },
  {
    name: "bot-chat", route: "studio/bot/b-plusie",
    steps: [{ record: { name: "thinking", seconds: 3 } }],
  },
  { name: "bot-answer", route: "studio/bot/b-plusie", themes: ["light"], steps: [{ tap: "^Publish now$", settle: 1200 }] },
  // Pictures and files in a bot chat: a picture from the bot's files folder, a web link, one outside the folder,
  // a file chip, a picture that fails; then the owner's own attachment, and the picture full screen.
  { name: "bot-media", route: "studio/bot/b-scout", settle: 1800, steps: [{ shot: "latest" }, { swipe: "down" }, { wait: 1200 }] },
  { name: "bot-media-viewer", route: "studio/bot/b-scout", settle: 1800, steps: [{ tap: "^Chat screen$", settle: 1500 }] },
  // A bot's applets (a progress bar whose height comes from its content, a chart, one the phone can't read) and, above
  // them, every kind of card; then an applet full screen.
  {
    name: "bot-applets", route: "studio/bot/b-ledger", settle: 2500,
    steps: [{ shot: "latest" }, ...[1, 2, 3, 4].flatMap((page) =>
      [{ swipe: "down" }, { swipe: "down" }, { swipe: "down" }, { wait: 800 }, { shot: `up-${page}` }])],
  },
  { name: "bot-applet-full", route: "studio/bot/b-ledger", settle: 2500, steps: [{ tap: "^Full screen$", settle: 1500 }] },
  {
    name: "bot-send", route: "studio/bot/b-scout", themes: ["dark"],
    steps: [{
      record: {
        name: "send", seconds: 4,
        steps: [
          { tap: "^Message Scout$", settle: 1000 },
          { type: "Anything urgent today?" },
          { shot: "keyboard" },
          { tap: "^Send$" },
        ],
      },
    }],
  },
  // The bot panel (docs/phone-bot-panel.md): each section, a nested child-thread tree, the browser's small window,
  // a thread link opening over the chat, and the swipe that brings the panel in.
  { name: "bot-panel-now", route: "studio/bot/b-plusie/now" },
  {
    name: "bot-panel-tree", route: "studio/bot/b-plusie/now",
    steps: [
      { tap: "^Show what Fix flaky pairing test started$", settle: 800 },
      { tap: "^Show what Read the pairing logs started$", settle: 800 },
      { tap: "^Show what Compare with last week.s run started$", settle: 800 },
    ],
  },
  { name: "bot-panel-browser", route: "studio/bot/b-plusie/browser" },
  { name: "bot-panel-limits", route: "studio/bot/b-plusie/limits" },
  { name: "bot-panel-settings", route: "studio/bot/b-plusie/settings" },
  { name: "bot-panel-about", route: "studio/bot/b-plusie/about" },
  { name: "bot-mini-player", route: "studio/bot/b-plusie/mini" },
  { name: "bot-thread-link", route: "studio/bot/b-plusie", steps: [{ tap: "^the pairing fix$", settle: 1200 }] },
  {
    name: "bot-panel-swipe", route: "studio/bot/b-plusie", themes: ["dark"],
    steps: [{ record: { name: "swipe", seconds: 4, steps: [{ swipe: "left" }, { wait: 1200 }, { back: true }] } }],
  },
];
