# mousse:// links on the phone

How the phone reads, draws and opens `mousse://` links, and what it still needs from desktop Mousse.

## Desktop's link grammar

Desktop references are to `mousse-agent/mousse`.

| Form | Made by | Desktop draws it as |
| --- | --- | --- |
| `mousse://thread/<id>` | `src/shared/threadLink.ts` (`threadLink`), thread references (`src/renderer/lib/threadReference.ts`), agent and bot replies | a thread chip with title, status and archived state (`src/renderer/components/ThreadChip.tsx`) |
| `mousse://thread/<node>:<id>` | `src/shared/bridge/routedIds.ts` (qualifies a routed thread's id with its computer's node id, `nod_` plus 26 characters, `src/shared/net/ids.ts`) | the same chip; offline or not-shared when that computer can't be reached |
| `[@Name](mousse://bot/<id>)` | `src/shared/botLink.ts` (`botTag`, `BOT_TAG`) | a bot tag (`src/renderer/components/bots/BotTag.tsx`) |
| `mousse://bot/<id>/message/<id>` | bot message references | a bot tag |
| `mousse://pair#<ticket>`, `mousse://pair?n=<name>#<ticket>` | `src/mms/netEngine/ticket.ts` (`sendLink`, `pairingLink`) | opens pairing (`src/main/pairLink.ts`, `src/renderer/components/netEngine/PairLinkHost.tsx`) |
| `mousse://net/join?…` | `src/mms/net/plus/enrollmentSeal.ts` (`enrollmentJoinUrl`), a QR payload | only a computer opens it |

In text, a thread address counts as a Markdown link `[words](mousse://thread/…)`, as `<mousse://thread/…>`, or bare
(`src/renderer/chat/components/agent-elements/markdown.tsx`, `prompt-links.ts`). Inside inline code or a code block it
stays text. A bot link is a Markdown link only. `src/renderer/utils/chatLinks.ts` (`classifyLink`, `routeLink`) opens
them in the app and never hands them to the browser.

## On the phone

- **Grammar** (`core/src/links.rs`, tests in `core/src/links_tests.rs`): one parser for both apps. It reads every form
  above. Ids must be 1–200 of `A-Z a-z 0-9 - _`, node ids must match desktop's alphabet exactly, and addresses must be
  printable ASCII of at most 4096 characters. Anything else is not a link. A pairing link must carry a ticket after
  `#`. Reading a link never acts on it.
- **Drawing**: Android draws each link as a chip inside the line (`android/ui/…/LinkChip.kt`,
  `android/app/…/MessageLinks.kt`). iOS text can't hold a button, so iOS tints the words and puts the same chips under
  the message (`ios/MousseUI/…/LinkChip.swift`, `ios/MessageLinks.swift`). A thread chip shows the thread's title and
  its state (Working, Needs you, Paused, Archived). The title comes from the home's lists, or from a lookup by id
  (`core/src/thread_peek.rs`, `routed.thread.snapshot` without the transcript, two at a time per computer, retried on
  Busy). An answer is kept for 20 seconds, at most 128 of them; a computer that couldn't be asked (offline,
  connecting) is asked again on the next look. A block of text shows at most 8 chips; further links stay tappable
  words.
- **Tap**: a thread opens over the screen it was tapped on, and Back returns there. A thread the home doesn't list
  (hidden, a subagent, archived) is looked up by id on the paired computers and opens on the one that has it. A bot
  link opens that bot's chat, and a pairing link opens pairing. Anything else shows a short note saying why, with
  Copy link.
- **Long press**: Open, Copy link, Share.
- **From outside the app**: Android's manifest takes `mousse://pair`, `mousse://thread` and `mousse://bot`. iOS
  registers the `mousse` scheme. The core checks the address first. A pairing link opens pairing, which asks before
  anything joins. A thread or bot link waits until the home is up, for a minute at most. On a cold start, the lookup
  waits up to 6 seconds while a computer is still connecting. A thread that takes a while to look up opens only if
  the person is still where they tapped. Android uses a link once: reopening the app from Recents doesn't open it
  again.

## What needs a desktop change

1. **Bots' own threads and private threads.** `OwnerRoutes.sharedThread` (`src/mms/bridge/routed/OwnerRoutes.ts`)
   refuses a bot-owned (`Thread.botOwned`) or private (`localOnly`) thread to every device, with `thread_not_found`.
   That is the same answer as a deleted thread, so the phone can only say "can't open here". Two changes are needed:
   a read route that lets a device with the bot's `full` level read that bot's own threads (`routed.thread.snapshot`
   and the conversation stream), and distinct refusal codes (`thread_private`, `thread_bot_owned`) so the phone can
   say which.
2. **Threads on a computer the phone isn't paired with.** No routed call relays a thread read through the paired
   computer to the person's other computers. A route that takes a `node` and forwards `routed.thread.snapshot` and the
   conversation stream over the computer-to-computer link would let these open.
3. **Which computer a node id is.** No phone-facing reply gives a paired computer's own node id, so the phone can't
   tell whether `nod_…:<id>` is a computer it's already paired with. For now it asks every paired computer for the
   thread id. If `net.info` carried the desktop's own `node` (see [bot panel](phone-bot-panel.md), gap 6), the link
   could go straight to the right computer, or say at once that the phone isn't paired with that computer.
