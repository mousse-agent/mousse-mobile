# Joiner wire contracts

Run `cargo test --locked --manifest-path core/Cargo.toml` from the repo root.

The test uses Cargo's resolved `mousse-net-core` checkout for both the vectors
and their upstream replay harness. It checks the linked ticket decoder and runs
the pinned harness for ticket parsing, route hints, direct codes, and full
invitation and Pair with IP transcripts. The hosts in those transcripts are
test fixtures. Cargo uses a separate target directory for the upstream tests.

To prove the test fails when the decoder loses the last character of a
fragment, run:

```sh
MOUSSE_M1_BREAK_TICKET_DECODE=1 cargo test --locked --manifest-path core/Cargo.toml --test joiner_contract
```

Expect a failing test with `ticket decode/round-trip failed for valid`.
