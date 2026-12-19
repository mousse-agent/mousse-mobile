# Mousse mobile

Follow [MooStack work](https://github.com/mousse-agent/mousse/tree/master/moostack/skills/work),
[slice](https://github.com/mousse-agent/mousse/tree/master/moostack/skills/slice), and
[test-the-claim](https://github.com/mousse-agent/mousse/tree/master/moostack/skills/test-the-claim).
Keep each slice in one independently mergeable PR. Use
[mousse-client](https://github.com/mousse-agent/mousse-client) for the mobile look and wording.

1. The phone never listens, makes invitations, or registers on a relay.
2. Nothing requires an account. Mousse Plus uses only the host's manifest. There is no Mousse ID support.
3. Pairing text matches the desktop wording for the same step.
4. All calls use one path. Status is the only gate. Errors use fixed kinds.
5. A write goes out at most once per request ID.
6. Caches are bounded by count and size. Read state directly over the owning computer’s pinned, authenticated connection. Bind stream records to the stream and owner advertised on that connection.
7. Use mousse-net by pinned tag, or full commit until a tag exists. Never copy engine code.
8. Keep codes, ticket secrets, and keys out of logs. Drop codes when their screen closes.
9. Each new check has a must-fail control.
10. Keep Rust builds small and bounded across worktrees: pass `CARGO_INCREMENTAL=0` for one-shot test or review builds. Share intermediates across worktrees with `build.build-dir` (Cargo 1.96+) and cap `build.jobs` in `~/.cargo/config.toml`.
