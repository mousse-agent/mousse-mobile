# Phone thread controls

The paired computer owns the thread and runs every turn. Put Model, Effort and Access immediately above the editor, within thumb reach and above the keyboard. A tap on Model opens a searchable sheet with recent choices above provider groups. A tap on Effort opens the current model's levels. Tap a row to apply and close either sheet. Use the same controls on a new draft, below the computer and project choices. Search is optional for long catalogs.

Show the computer and effective model, effort and access. Group by provider and distinguish accounts when a model appears more than once. Remember recent confirmed picks per paired computer. Existing threads follow the owner's saved settings. New drafts start with the computer's project or global default, with recent choices one tap away. Changes during a run apply to the next turn. Use labeled touch targets and a selection haptic where supported. Keep the draft when changing settings.

Use the owner's settings revision for writes. Keep sends and settings writes ordered. If an instance disappears, show its saved name and let the person pick an available model. Older hosts keep text sending available and explain unavailable settings at the control. Read fresh state after a stale revision or uncertain write. The host enforces the paired device's permission ceiling.

## Inventory

Mousse Net app-session framing carries RPCs and streams over the encrypted paired connection. Desktop Mousse defines the application methods in src/shared/bridge/routed.ts and src/mms/bridge/remote/MmsBackend.ts. The legacy React phone uses older leaf RPCs in src/connection/computerSession.ts, with controls in ThreadComposer, ComposerSheets and NewThreadScreen.

| Control | Desktop and legacy phone | Paired API | Phone decision |
| --- | --- | --- | --- |
| Model and provider account | Both offer model choices by provider. Desktop manages sign-ins. | composer.options advertises provider instances and defaults. threads.get and threads.setModel read and write overrides. | Now. Model chip and searchable provider sheet. Account setup stays on desktop. |
| Reasoning effort | Desktop offers per-model levels. Legacy reads model variants. | Catalog model efforts, modelOverride.effort and threads.setModel. | Now. Separate Effort chip for two taps. |
| Access | Desktop offers Ask, Accept edits, Auto and Full. Legacy displays effective access. | composer.options gives default and limit. threads.get exposes override. threads.setPermissionMode writes with a revision. | Now. Access chip that respects the paired device limit. |
| Plan, Agent, Build and skills | Desktop distinguishes modes and project skills. Legacy composer offers modes and skills. | composer.options lists modes, commands and skills. Routed send supports mode and skill fields, subject to version. | Later. Add a composer menu after checking the per-mode behavior. |
| Queue, steer and stop | Desktop and legacy let the person queue or steer. Desktop also supports queue editing and reordering. | queue.list, enqueue, edit, reorder, remove and promoteToSteer. orchestrator.steer and abort target a run. | Now for existing send, steer and stop. Later for queue management after M14. |
| Questions and approvals | Both show inline questions and approval choices. Desktop manages persistent rules. | pendingQuestions and answerQuestions. Host controls available answers. | Now for existing cards. Permanent rules stay on desktop. |
| Attachments and quotes | Desktop supports files, images, clipboard, path suggestions and quotes. Legacy supports images and files. | Attachment staging and send fields. Quotes can be sent as text. | Now for existing attachments. Later for suggestions, quotes and previews. |
| Slash commands and quick actions | Desktop offers workflow commands and shortcuts. Legacy shows slash suggestions and favorites. | composer.options lists portable commands and skills. Routed actions have separate project-scoped methods. | Later. Inline slash suggestions and a short recent-actions list. Desktop window commands stay there. |
| Mentions | Desktop suggests threads, files and bots. | Thread lists, chatReferences.resolve and workspace reads. Sending rich chips needs the desktop message format. | Later. Inline suggestions after typing a mention. |
| New thread and checkout | Desktop chooses computer, project, worktree, base branch and model. Legacy picks computer, project, worktree and model. | threads.create takes project and checkout. Model and access are separate writes before first send. | Now for computer, project, model and effort. Later for advanced checkout choices. |
| Fork, side chat and merge back | Desktop forks from a message or turn and can merge back. | thread.fork and thread.mergeBack are versioned. | Later. Message long-press. |
| Thread actions and context | Desktop offers rename, pin, settle, archive, expiry, title regeneration, context use and compaction. Legacy has thread options and context usage. | Routed thread metadata and context methods cover these controls in part. | Later. Thread menu and context details. |
| Bot settings | Desktop sets model, depth, time and access. Legacy has bot chats. | Native bot chat supports reading and sending. General bot settings are outside the routed thread API. | Later. Needs versioned host-authorized settings reads and writes. |
| Workspace, terminal and hosting | Desktop has files, Git and terminal. Legacy has workspace surfaces. | Native workspace file reads exist. | Now for existing files. Terminal deferred. Never for hosting, listener setup or Mousse ID. |
| Dictation | Desktop captures audio and runs a local speech worker or provider. Legacy uses a paired computer's speech relay. | Legacy speech.options, upload and transcribe support bounded upload and progress. Check paired endpoint availability before reuse. | Later. Reserve placement beside attachment and send. |

## Dictation

Tap the mic to record. Choose a paired speech computer independently from the thread's computer. Send bounded audio chunks over the encrypted pairing. Show recording, cancel and partial text. Insert the final text at the cursor in the same draft for editing before send. Preserve typed text through cancellation, disconnection and navigation.

Desktop's renderer captures PCM and uses local speech workers such as Whisper, Parakeet and Moonshine, or a configured provider. The legacy relay uploads indexed audio chunks and returns transcription progress. Reuse that host path where it is advertised. True live capture needs versioned start, chunk, finish and cancel messages, ordered partial and final text, backpressure and a desktop worker that runs without a composer window. Discard temporary audio on completion, cancellation or timeout. A paired computer with a local speech model must work without Mousse Plus. Plus can add routing convenience.

## Shipping

Keep the settings projection and native settings surfaces together. Create opens the blank thread after computer and project selection. Its normal composer owns the draft and gives the same two-tap settings controls before the first message. If creation is uncertain, check the thread list before trying again. Verify on both simulators in light and dark with the keyboard open. Coordinate composer placement with M13 and leave send ownership with M14.
