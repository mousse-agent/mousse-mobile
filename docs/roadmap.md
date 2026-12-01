# Roadmap

Where the app stands on `main`. Ticked items are merged; unticked items are
not available yet and have no date.

- [x] **M0** Native app skeleton on a shared Rust core
- [x] **M1** Wire protocol contract tests ([contracts](../contracts/README.md))
- [x] **M2** Device identity and secure key storage
- [x] **M3** Pairing by QR code, link or pasted link, including same Wi-Fi with no internet
- [ ] **M3** Pair with IP (needs a newer mousse-net than the pinned v1.3.0)
- [x] **M4** Connection status and reconnect in the foreground
- [x] **M5** Cloudflare Tunnel, self-hosted relay and Mousse Plus relay (production Plus still needs a real-phone check)
- [x] **M6** Computers and threads lists
- [x] **M7** Thread view and transcript history
- [x] **M8** Sending text and pictures
- [x] **M9** Bots
- [x] **M10** Questions, approvals, Stop, Steer, and model, effort and access controls
- [x] **M11** Browse workspace files and preview text and images
- [ ] **M11** Terminals (deferred)
- [ ] Voice dictation
- [x] **M12** Local release builds and an Android test build on Releases
- [x] **M21** One home across every paired computer: threads, bots and usage together, new threads in any project ([phone home](phone-home.md))
- [x] **M26** `mousse://` links as chips in every message, opened in the app and from outside it ([phone links](phone-links.md))
- [ ] **M26** Links to bots' own threads and to threads on unpaired computers (needs desktop changes; see [phone links](phone-links.md))
- [ ] **M21** One pairing that brings in all of a desktop's linked computers (needs a desktop and mousse-net change; see [phone home](phone-home.md))
- [ ] **M12** iPhone test build, and real-phone checks for every route
- [ ] Google Play and TestFlight
