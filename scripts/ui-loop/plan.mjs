// The screens the UI loop visits in demo mode. route and world are demo-mode launch extras
// (docs/agent-ui-loop.md); steps run after launch; each screen ends with a screenshot.
// Step kinds: tap (regex on text or label), type, wait (ms), swipe (up|down|left|right),
// back, shot (extra screenshot suffix), record { name, seconds, steps }.
export const plan = [
  // The UI library's gallery: every component in its states. Swipes capture it top to bottom; the sections that
  // move or open a sheet also have their own route, so a walk that can't swipe (iOS through simctl) still sees them.
  {
    name: "components", route: "components",
    steps: [
      { shot: "1" }, { swipe: "up" }, { shot: "2" }, { swipe: "up" }, { shot: "3" }, { swipe: "up" }, { shot: "4" },
      { swipe: "up" }, { shot: "5" }, { swipe: "up" }, { shot: "6" }, { swipe: "up" }, { shot: "7" }, { swipe: "up" },
      { shot: "8" }, { swipe: "up" },
    ],
  },
  { name: "components-faces", route: "components/faces" },
  { name: "components-sheet", route: "components/sheet" },
  { name: "computers", route: "computers" },
  { name: "computers-empty", route: "computers", world: "empty" },
  { name: "pairing", route: "pairing" },
  { name: "pairing-invite", route: "pairing/invite" },
  { name: "pairing-code", route: "pairing/code" },
  { name: "pairing-wrong-code", route: "pairing/wrong-code" },
  { name: "pairing-waiting", route: "pairing/waiting" },
  { name: "pairing-failed", route: "pairing/failed" },
  { name: "threads", route: "studio" },
  { name: "threads-loading", route: "laptop" },
  { name: "threads-offline", route: "nas" },
  { name: "threads-update-needed", route: "old" },
  { name: "threads-empty", route: "fresh" },
  { name: "thread-markdown", route: "studio/thread/t-markdown", steps: [{ shot: "latest" }, { swipe: "down" }] },
  {
    name: "thread-running", route: "studio/thread/t-running",
    steps: [{ record: { name: "working", seconds: 3 } }],
  },
  { name: "thread-question", route: "studio/thread/t-question" },
  { name: "thread-approval", route: "studio/thread/t-approval" },
  { name: "thread-failed", route: "studio/thread/t-failed" },
  { name: "thread-stopped", route: "studio/thread/t-stopped" },
  { name: "thread-empty", route: "studio/thread/t-empty" },
  { name: "thread-long", route: "studio/thread/t-long" },
  { name: "thread-loading", route: "laptop/thread/t-loading" },
  { name: "thread-offline", route: "studio/thread/t-offline" },
  { name: "composer-keyboard", route: "studio/thread/t-markdown", steps: [{ tap: "^Message$", settle: 1200 }, { type: "Looks good, ship it" }] },
  { name: "model-picker", route: "studio/thread/t-markdown", steps: [{ tap: "^Model", settle: 1200 }] },
  { name: "files", route: "studio/thread/t-markdown", steps: [{ tap: "^Files$", settle: 1000 }] },
  { name: "file-text", route: "studio/thread/t-markdown", steps: [{ tap: "^Files$", settle: 1000 }, { tap: "^README\\.md$", settle: 1000 }] },
  { name: "new-thread", route: "studio/new" },
  { name: "bots", route: "studio/bots" },
  { name: "bots-empty", route: "fresh/bots" },
  { name: "bots-loading", route: "laptop/bots" },
  {
    name: "bot-chat", route: "studio/bot/b-plusie",
    steps: [{ record: { name: "thinking", seconds: 3 } }],
  },
  { name: "bot-answer", route: "studio/bot/b-plusie", themes: ["light"], steps: [{ tap: "^Publish now$", settle: 1200 }] },
  {
    name: "bot-send", route: "studio/bot/b-scout", themes: ["dark"],
    steps: [{
      record: {
        name: "send", seconds: 4,
        steps: [
          { tap: "^Message$", settle: 1000 },
          { type: "Anything urgent today?" },
          { shot: "keyboard" },
          { tap: "^Send$" },
        ],
      },
    }],
  },
];
