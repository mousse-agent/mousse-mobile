# Phone thread controls

The paired computer owns the thread and runs every turn. The composer stays one line, so Model, Effort and Access live in one controls sheet opened from the thread's title bar: a button showing the thread's provider mark, next to Files (with a small warning-coloured shield when access is Full). The sheet has a collapsible row for each, showing its current value; opening Model gives search, recent choices and provider groups, Effort the current model's levels and Access the modes. A pick applies at once and folds the row back. A new, empty thread shows the same rows inline under its welcome line, so it can be set up before the first message; once it has messages they move to the title bar.

Show the computer and effective model, effort and access. Group by provider and distinguish accounts when a model appears more than once. Remember recent confirmed picks per paired computer. Existing threads follow the owner's saved settings. New drafts start with the computer's project or global default, with recent choices one tap away. Changes during a run apply to the next turn. Use labeled touch targets and a selection haptic where supported. Keep the draft when changing settings.

Use the owner's settings revision for writes. Keep sends and settings writes ordered. If an instance disappears, show its saved name and let the person pick an available model. Older hosts keep text sending available and explain unavailable settings at the control. Read fresh state after a stale revision or uncertain write. The host enforces the paired device's permission ceiling.

## Inventory

Mousse Net spec/app-session.md defines RPC framing, method discovery via net.info, and streams over the encrypted paired connection. It specifies settings revision guards for setModel v2 and setPermissionMode v3. Desktop Mousse defines the application methods in src/shared/bridge/routed.ts and src/mms/bridge/remote/MmsBackend.ts. The legacy React phone uses older leaf RPCs in src/connection/computerSession.ts, with controls in ThreadComposer, ComposerSheets and NewThreadScreen.

| Control | Desktop and legacy phone | Paired API | Phone decision |
| --- | --- | --- | --- |
| Model and provider account | Both offer model choices by provider. Desktop manages sign-ins. | composer.options advertises provider instances and defaults. threads.get and threads.setModel read and write overrides. | Now. Model chip and searchable provider sheet. Account setup stays on desktop. |
| Reasoning effort | Desktop offers per-model levels. Legacy reads model variants. | Catalog model efforts, modelOverride.effort and threads.setModel. | Now. Separate Effort chip for two taps. |
| Access | Desktop offers Ask, Accept edits, Auto and Full. Legacy displays effective access. | composer.options gives default and limit. threads.get exposes override. threads.setPermissionMode writes with a revision. | Now. Access chip that respects the paired device limit. |
| Plan, Agent, Build and skills | Desktop distinguishes modes and project skills. Legacy composer offers modes and skills. | composer.options lists modes, commands and skills. Routed send supports mode and skill fields, subject to version. | Later. Add a composer menu after checking the per-mode behavior. |
| Queue, steer and stop | Desktop and legacy let the person queue or steer. Desktop also supports queue editing and reordering. | queue.list, enqueue, edit, reorder, remove and promoteToSteer. orchestrator.steer and abort target a run. | Now for existing send, steer and stop. Later for queue management after M14. |
| Voice chat and read aloud | Desktop offers a live voice turn, mute, interrupt and end. Legacy has remote speech playback. | The legacy speech relay can transcribe and synthesize. Continuous voice chat needs host coordination. | Later. Finish editable dictation first. |
| Questions and approvals | Both show inline questions and approval choices. Desktop manages persistent rules. | pendingQuestions and answerQuestions. Host controls available answers. | Now for existing cards. Permanent rules stay on desktop. |
| Attachments and quotes | Desktop supports files, images, clipboard, path suggestions and quotes. Legacy supports images and files. | Attachment staging and send fields: `images`, and `files` from `orchestrator.send` version 11 (`net.info` `threadFiles`). A bot's send takes any file as `sent`. Quotes can be sent as text. | Now for photos, the camera and files. See [Composer row](#composer-row). Later for suggestions, quotes and previews. |
| Slash commands and quick actions | Desktop's window runs its `/` commands itself before sending and lists the computer's skills. Bot chats have their own list. | composer.options lists portable commands and skills. Bot commands and quick actions are not listed to devices. | Now for thread commands and skills. See [Slash commands and mentions](#slash-commands-and-mentions). Later for bot chats. |
| Mentions | Desktop suggests skills, files and (in bot chats) bots. | composer.options skills, routed files.search. Sending rich chips needs the desktop message format. | Now for skills and files, as plain `@` text. Later for bots and threads. |
| New thread and checkout | Desktop chooses computer, project, worktree, base branch and model. Legacy picks computer, project, worktree and model. | threads.create takes project and checkout. Model and access are separate writes before first send. | Now for computer, project, model and effort. Later for advanced checkout choices. |
| Private threads and expiry | Desktop can create local-only threads and set auto-archive. Legacy can set expiry from thread options. | threads.setExpiry is routed. The paired create method has no localOnly flag. | Later for expiry in the thread menu. Never for a desktop-local private thread in a paired portal. |
| Fork, side chat and merge back | Desktop forks from a message or turn and can merge back. | thread.fork and thread.mergeBack are versioned. | Later. Message long-press. |
| Thread actions and context | Desktop offers rename, pin, settle, archive, expiry, title regeneration, context use and compaction. Legacy has thread options and context usage. | Routed threads.rename, pin, archive, regenerateTitle, setExpiry and orchestrator.contextUsage cover these controls in part. | Later. Thread menu and context details. |
| Bot settings | Desktop sets model, depth, time and access. Legacy has bot chats. | Native bot chat supports reading and sending. General bot settings are outside the routed thread API. | Later. Needs versioned host-authorized settings reads and writes. |
| Workspace, terminal and hosting | Desktop has files, Git and terminal. Legacy has workspace surfaces. | Native workspace file reads exist. | Now for existing files. Terminal deferred. Never for hosting, listener setup or Mousse ID. |
| Dictation | Desktop captures audio and runs a local speech worker or provider. Legacy uses a paired computer's speech relay. | Legacy speech.options, upload and transcribe support bounded upload and progress. Check paired endpoint availability before reuse. | Now with the phone's own recognizer, beside attachment and send. Later through a paired computer. See [Dictation](#dictation). |

## Slash commands and mentions

There is no `/` button: the composer watches what is typed, as desktop's does. `/` at the start of a thread's message
opens a list docked on the composer with recent picks, then commands, then skills; `/` after a space or a line break
lists only the skills, and a pick goes where it was typed. Each row has an icon, the name and one line on what it does. Typing filters
it: exact names, then prefixes, then names and descriptions that contain the text. The list comes from the thread's
computer (`routed.composer.options` with the thread, the read that also gives the models). The phone keeps up to 24
lists in memory, so the list opens at once and is read again in the background each time it opens.

Desktop's window runs its commands itself; a `/compact` sent as text is refused by the computer. The phone does the
same for the commands the computer offers to devices: `/stop` stops the turn, `/steer <prompt>` steers it (or sends
the text when nothing runs), `/new` opens the new-thread sheet and `/skills` lists the skills. A command that takes
text shows its hint above the field after it is picked. `/usage` is left out until the phone has a usage view. Any
other `/word` is sent as written, so the computer's own rules apply (a `/skill-name` there runs that skill).

A picked skill is written `@name` in the message, as on desktop. On send the first `@name` of a known skill is taken
out and the message goes with `mode: {type: "skill", skillId}`; the computer checks the skill. Type `@` for skills and
the thread's files (`routed.files.search`), anywhere after a space; a file is written `@path` relative to the thread's
folder. The lists follow the caret on Android (iOS's field doesn't say where its caret is, so there they read the end
of the text). A space ends the word; Back (Android) or Escape on a hardware keyboard closes a list until the next
keystroke, and iOS also closes it when the field loses focus.

In a bot chat `@` lists the owner's other bots on the chat's computer, with their faces (names that start with the
typed text first, at most eight), as desktop's bot chat does. The chat's own view carries only its bot, so the chat
reads the computer's bot list once the first `@` is typed. A pick shows `@Name` in the field; when the message goes,
each `@Name` still standing becomes desktop's tag, `[@Name](mousse://bot/<id>)`, in the text (bot chats have no
mention field), and the owner's bubble shows it as `@Name` again. Desktop also offers bots of the owner's other
computers in a local bot chat; the phone offers the chat's computer's bots only.

Bot chats get no list yet. Desktop keeps its bot commands (`/clear`, `/stop`, `/status`, `/pause`, `/resume`,
`/memory`, `/forget`, `/reset`, `/model`) in its window and runs them through bot methods; a device cannot read that
list, and the same text sent to a bot is just a message. It needs a listed command set for devices in the bot method
table, after which the phone can run them through the bot methods devices already reach.

## Composer row

The composer is one library component on both phones (`MessageComposer` in android/ui and ios/MousseUI), used by threads and bot chats, laid out as WhatsApp's: one rounded field that grows only with the text (up to six lines) and the round send button outside it on the right. Inside the field: emoji, the text, the paperclip, the mic. Once the keyboard is up and the first letter is typed, emoji and the mic slide to the right and fade (180 ms, ease-out; at once with reduced motion), leaving the paperclip and more room for the text; they come back when the field is emptied. The circle is send (quiet when there is nothing to send), Stop while a turn runs and the field is empty (desktop's square in the accent colour), and Done while dictating. With words typed during a run it queues, and Steer sits in the field. The mic stays in the field rather than in the circle, so dictation is there during a run too. The slot above the text takes attachments waiting to go and a quoted reply.

Emoji opens the emoji panel ([Emoji](mobile-design.md#emoji)) in the keyboard's place and at its height, so the composer doesn't move; its button turns into a keyboard to go back. A pick goes in at the caret on Android and at the end on iOS (SwiftUI's field doesn't say where its caret is); backspace takes off one whole emoji. Tapping the message field brings the keyboard back and closes the panel. Searching shows a short panel above the keyboard; the back arrow or the back key returns to the full panel. Recent is read when the panel opens, so it doesn't move while picking.

The mic dictates with the phone's own recognizer ([Dictation](#dictation)): OS dictation, not Mousse's. While it listens, the words stream into the field (at the caret on Android, at the end on iOS), the field waits, and the time, the wave, Cancel and Done take the controls' place. Done keeps the words for editing; Cancel puts the field back as it was.

The paperclip opens Photos, Camera and Files.

- Photos and Camera add pictures, as before, up to the chat's limit.
- Camera uses the phone's camera app (Android) or the system camera (iOS). It asks for the camera the first time.
- Files reads what the chat takes when the sheet opens (`MobileComposer.file_policy`):
  - A thread's computer lists it in `net.info` as `threadFiles { v: 1, maxFiles, maxBytes, extensions }` and must offer `orchestrator.send` version 11. The phone keeps at most 10 files and 18 MB together, whatever it claims.
  - A bot's chat takes any file, 10 of them and 25 MB together, where its computer can stage bot files.
  - Otherwise the row stays and says "Your computer doesn’t accept files from phones yet." A computer the phone can't reach says so instead.
- A picked file is copied into the app's cache and refused there, before it is added, by count, extension and size (`file_refusal`). The computer checks each file again, including that its first bytes match its name.
- A thread's files go up as one staged value `files`, `[{ name, data }]` with the bytes in plain base64, beside `images`. A bot's files go with its pictures as `sent` files. A retry sends the same files.

## Dictation

Tap the mic to record. Choose a paired speech computer independently from the thread's computer. Send bounded audio chunks over the encrypted pairing. Show recording, cancel and partial text. Insert the final text at the cursor in the same draft for editing before send. Preserve typed text through cancellation, disconnection and navigation.

Desktop's renderer captures PCM and uses local speech workers such as Whisper, Parakeet and Moonshine, or a configured provider. The legacy relay uploads indexed audio chunks and returns transcription progress. Reuse that host path where it is advertised. True live capture needs versioned start, chunk, finish and cancel messages, ordered partial and final text, backpressure and a desktop worker that runs without a composer window. Discard temporary audio on completion, cancellation or timeout. A paired computer with a local speech model must work without Mousse Plus. Plus can add routing convenience.

### Today: the phone's own recognizer

Until a paired computer can listen, the mic uses the phone's speech recognizer: Android's `SpeechRecognizer` (on the
device when it can, else the default service asked to prefer offline) and iOS's `SFSpeechRecognizer` on the
microphone (on the device when supported). It is OS dictation, not Mousse's: no audio leaves the phone through
Mousse. Partial text streams in while the person talks; Done keeps it in the draft for editing, Cancel drops it.
The microphone (and on iOS speech recognition) is asked for on the first tap, and a refusal says where to allow it.

The parts are split so the source can change. `DictationSource` (Kotlin interface, Swift protocol) has `start`,
`finish` and `cancel`, and reports partial and final text, the level, a failure of a fixed kind (permission
denied, unavailable, no speech, network, busy, failed) and the end. The state holder (`rememberDictation`,
`Dictation`) and the library's `ListeningBar` and `MicButton` only see that contract, so a source that streams the
microphone to a paired computer's speech model replaces the OS one without touching the composer.

## Shipping

Keep the settings projection and native settings surfaces together. Create opens the blank thread after computer and project selection. A single pre-create transaction with model, effort and access would require versioned model and permissionMode input on routed threads.create. The local desktop create handler already understands those fields. Its normal composer owns the draft and gives the same two-tap settings controls before the first message. If creation is uncertain, check the thread list before trying again. Verify on both simulators in light and dark with the keyboard open. Coordinate composer placement with M13 and leave send ownership with M14.
