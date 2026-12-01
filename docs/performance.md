# Speed

How the phone keeps opening things fast on a slow link, and how to measure it.

## What the phone does

- **Cache on the phone.** The core keeps the thread list, the newest messages of
  each thread opened or read ahead, the bots and bot chats, and bot faces in
  the app's private folder (`view-cache/<computer key>/`). It holds at most
  256 files and 24 MB, and the least recently used files go first. Every screen
  shows its cached copy at once and then reads live from the computer.
  "Forget computer" deletes that computer's cache, and so does a computer that
  refuses the phone. While the cached copy is shown, a thread hides its running
  state and questions, and a bot chat can't send or answer, until the computer
  confirms them.
- **Read on from the saved position.** A cached thread or list keeps the stream
  position it was read at. When the computer still has that stream, the phone
  subscribes after that position and reads only what changed (a few hundred
  bytes) instead of the newest 200 messages again (up to 16 MB). When the
  phone leaves a thread it keeps the computer's stream open for 4 minutes, so
  going back reads on from there.
- **Read ahead.** Once the list is live, the newest 3 threads and then the bots
  and 2 bot chats are read into the cache in the background. A thread is read
  ahead at most every 3 minutes, and only when its cached `updatedAt` differs
  from the list's. Bots are read ahead at most every 10 minutes per computer.
- **Direct and relay at the same time.** Connecting searches the direct routes
  and, 300 ms later, the relay. The first to connect is used. A route that
  times out (a saved LAN address on mobile data) no longer stops the relay from
  being tried. When the relay worked last, it starts at once.
- **Relay to direct, and back.** The phone looks for its computers on the
  Wi-Fi (`_mousse._tcp`, NSD on Android, Bonjour on iOS) when it connects,
  after a network change and on probes while a computer is reached through
  the relay: 1 s after connecting, then waits doubling to 5 minutes, within a
  fifth either way, and again at once on return to the foreground. A browse
  listens for 3 s at most, is reused for 60 s, and is skipped off Wi-Fi. A
  direct path must pass the same pinned TLS handshake, authorization and app
  hello as the relay. One on the same network replaces the relay at once; any
  other must not be slower than the relay by more than 20 ms (best of 3
  pings). Calls running on the relay finish there (up to 20 s) before it
  closes, and streams reopen on the direct path from their cursors. If the
  direct path ends, the relay is dialled at once; a direct path that ended
  within a minute holds probes off for 1 minute, doubling up to 30. The route
  that worked is saved, so the next start tries it first. Nothing probes in
  the background. Connection and speed shows the path, when and why it last
  changed, and why direct is not available.
- **Background.** Connections stay open for 3 minutes after the app leaves the
  screen. On return the phone pings the connection (0.8 s) and replaces it if
  it does not answer. If the connection dropped while away, it reconnects at
  once without waiting for a timer. For the first 5 seconds of trying, a
  computer shows as Connecting, not Offline. A list or bot chat already shown
  stays on screen through a dropped connection.
- Pages of large replies are fetched 4 at a time, and a bot chat asks for the
  device's access while the chat opens instead of after.

## Measure on a phone or emulator

The core times what a person waits for. It logs each span on Android under
logcat's `MoussePerf` tag, and shows them in the app under a computer's
**Connection and speed**, with a copy button. That screen also says whether the
phone reaches the computer directly or through a relay, and how long connecting
took.

~~~text
adb logcat -s MoussePerf
open thread big: cache 1ms, first content 193ms, live 193ms | 1 calls, 299 B in, 236 B out | cache hit
~~~

- `cache`: the cached copy was shown.
- `first content`: the first live data was shown.
- `live`: caught up with the computer and fully usable.
- `calls`: app requests that waited for an answer, one round trip each.
- `in` and `out`: app bytes. These counts cover the whole phone while the span
  ran, so a read-ahead running at the same time is included.

Spans: `cold start` (from the process starting, with `home shown` and
`threads shown`), `connect` (`direct` or `relay`), `threads list`,
`open thread`, `bots list`, `open bot chat`, `resume`, and the `prefetch` ones.

## Measure on this computer

[tools/perf-link](../tools/perf-link/) runs the core against a real engine host
acting as the desktop, through a TCP shaper. The shaper adds round-trip delay,
a bandwidth limit and 1% segment loss. For the relay links it puts a real
`mousse-relay` from mousse-net in the path, and gives the phone only a dead LAN
address, as on mobile data. Thread sizes follow real threads: the newest 200
messages are about 155 KB at the median and 760 KB at the 99th percentile.

~~~bash
cargo run --release --manifest-path tools/perf-link/Cargo.toml
PERF_LINKS=relay70 PERF_AWAY=5,30,120,200,30cut cargo run --release --manifest-path tools/perf-link/Cargo.toml
~~~

| Setting | What it does |
| --- | --- |
| `PERF_LINKS` | `lan`, `direct70`, `relay70`, `relay150` |
| `PERF_AWAY` | Background returns to time: seconds away, and `cut` to drop the connection while away |
| `PERF_DEAD=fast` | The dead LAN address fails at once instead of timing out (needed for builds before the race) |
| `PERF_PASSES=0` | Only the background returns |

`serve` runs only the desktop behind the shaper, for the app on an Android
emulator. It prints a pairing link and code, and allows every pairing:

~~~bash
PERF_LINKS=direct70 cargo run --release --manifest-path tools/perf-link/Cargo.toml -- serve
adb shell am start -a android.intent.action.VIEW -d '<link>' work.mousse.mobile
~~~

`serve-upgrade` runs the desktop on a real relay with a direct listener, for
the relay-to-direct check on an emulator. Run the `adb reverse` line it prints
first: the phone never dials a relay on a LAN address such as 10.0.2.2, so the
relay is on the emulator's own loopback. Pair with its link and code: that
goes direct and enrolls the relay key, then the direct listener shuts and the
phone is left on the relay. Type `on` to listen on a new port the phone does
not know, and run the `adb` line it prints: debug builds take `test-lan` as if
the browse found it, since the emulator's NAT hides multicast. Type `off` to
shut it again; the phone falls back to the relay.

~~~bash
cargo run --release --manifest-path tools/perf-link/Cargo.toml -- serve-upgrade
~~~

The emulator and the harness don't show a real phone's radio, its carrier's
handling of LAN addresses, or iOS suspending the app.
