# App session framing vectors

`session.json` is the upstream fixture from mousse-net commit
`c028c915e6336ba3d4c156bf5387594e7b9dd6b5`, copied byte for byte from
`spec/vectors/app-session/session.json`. The engine remains pinned by tag.

```sh
cargo test --locked --manifest-path core/Cargo.toml app_session_vector_framing
MOUSSE_M6_BREAK_SNAPSHOT_FRAME=1 cargo test --locked --manifest-path core/Cargo.toml app_session_vector_framing
```

The control removes one byte from a snapshot signature part. Expect the frame
length assertion for the stale cursor case to fail. The vectors exercise
framing, hello, and RPC envelopes. The snapshot uses stand-in signature bytes.
The production records path checks the 64-byte signature field, stream ID,
owner node, and subject. The paired desktop's authenticated connection supplies
the descriptor used for these checks. The client retains only the projected
list and cursor in memory, so there are no stored signatures to migrate.

Desktop hosts advertise `stream.open` in `net.info.routed`. Use the epoch from
the routed open reply for the initial subscription. The desktop record store
requires an epoch of at least one.
