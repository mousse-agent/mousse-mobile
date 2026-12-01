# One home on the phone

The phone opens on one place with everything from every computer it is paired with, the way
desktop Mousse shows linked computers in one sidebar. You start and continue work in projects
wherever they live; a computer is a quiet label on a row, not a place you go into.

## What a paired phone can see

A phone sees **only the computers it paired with directly**. It cannot see a desktop's linked
computers through that desktop:

- Desktop merges other computers' threads and projects for its own windows only
  (`listedThreadsFor` adds them only for `clientType === 'gui'`, `src/mms/protocol/threadVisibility.ts`);
  a phone's routed calls run as `bridge` (`src/mms/bridge/routed/OwnerRoutes.ts`), so it gets local rows.
- A routed call never goes on to a third computer (`computerErrors.ts`, `ThreadRouter.ts`), and a
  qualified id (`<computer>:<thread>`) from a phone is refused as `thread_not_found` (`OwnerRoutes.ts`).
- `devices.read`, which lists linked computers, refuses phones with `not_a_computer` (`devicesHost.ts`).
- mousse-net's `spec/app-session.md` has no computer list, roster or forwarding.

So the home merges the phone's own pairings. Pair each computer once and they all show together.

## The home

WhatsApp's familiar layout, in Mousse's look (tokens, lit surfaces, bot faces):

- **Top bar:** "Mousse" on the left; New thread and Settings on the right.
- **Search** across threads, projects, computers and bots.
- **Filter chips:** All, Unread, Needs you, Working, then projects (recent first). A project is one
  chip however many computers have it.
- **Archived** row with its count at the top of the list.
- **Rows:** project tile (monogram in the project's hue), title, project and status ("Working 5m",
  "Needs you"), time, pin and unread dot. The computer is a small quiet label, shown once two or
  more computers are paired. Long-press selects rows (pin, archive, mark read); swipe archives.
- **New thread** button at the bottom right; **tabs** Threads, Bots, Usage with unread counts.
- **Settings:** Connections first (each computer, online or offline, how it is reached, forget,
  pair another), then About.
- First run with nothing paired still starts at pairing.

## Rules

1. Threads from every paired computer are one list: pinned first, then newest `updatedAt`. The same
   thread id on two computers is two rows (`<computer>:<thread>`).
2. Projects match across computers by name, ignoring case. Desktop matches by Git root commit and
   normalised remote (`src/mms/bridge/remote/projectMatch.ts`), which a phone is not sent.
3. A computer that is offline or needs an update keeps its rows from the saved copy, dimmed; they open
   nothing and show no status. A computer that removed this phone shows nothing; Settings says why.
4. New thread: pick the project first (recent first, searchable, "No project" on top), then where it
   runs only when two or more reachable computers have it. The default is the computer this phone last
   started a thread on for that project, else the one with the project's newest thread, else the first
   by name. An offline computer is never the default. The thread then opens on its welcome: the animated
   Mousse mark, desktop's line for the time of day, and the model, effort and access controls.
5. Unread is desktop's unseen "Done". Opening the thread on the phone calls `threads.markSeen`.
6. Pin and archive go to the computer that owns the thread, once per request id. Archiving a working
   thread asks first, then sends `force`.
7. Each computer's lists arrive on its own connection and merge as they come; one slow or offline
   computer never holds up the rest.
8. The saved copy per computer keeps at most 400 threads, 100 archived, 300 projects and 64 bots in
   512 KiB, written at most every 10 seconds, and is deleted by Forget. The home opens from it at once
   and is read-only from it. Every action goes over the owning computer's own connection.

The merge, the saved copy and the choice of computer live in the Rust core (`core/src/home*.rs`), so
both phones behave the same; demo mode runs the same merge on fixture records.

## Usage

Desktop's usage page (limits per provider, history per model, day and project) is not served to
phones: `usage.history` is local-only in `src/shared/bridge/routed.ts`, and `providers.*` refuse other
callers. The one usage a phone can read is the provider a bot talks on (`talk.usage` on the bot's chat
stream). The Usage tab reads that from each shared bot on each connected computer: how much is left of
each limit and when it resets, the tightest provider first, per computer as a quiet detail.

## Desktop and mousse-net changes this needs (not made here)

**One pairing that brings in all linked computers:**

1. Desktop: when the reader is a phone allowed to, add the merged rows (`MergedLists.threads()` and
   `projects()`) to its private `mousse.lists` snapshot, each with `node`, a qualified id and
   `offline`/`notShared`, plus `computers: [{node, name, status}]`.
2. Desktop: let `routed.*` calls and `routed.stream.open {kind:"thread"}` with a qualified id go one hop
   to that computer for this phone, with frames signed by the host.
3. mousse-net: document the qualified-id grammar, `node` and `computers` in `spec/app-session.md`, and
   bump the advertised `stream.open` and `threads.list` versions.
4. Gate: off by default, a per-phone switch beside "Agents may change"; each linked computer still
   judges the call against the host's own grant there; no third hop.

**Smaller ones:**

- Thread previews: add `lastReply` and `lastRun` to the private lists rows (`MmsListsSource.ts`).
- Matching projects like desktop: add each project's normalised remotes (or root commit) to its row.
- Usage: a `usage.limits` routed read (cached readings only) and `usage.history` for phones, both
  class `view`.
