import SwiftUI

/// Debug-only: every component of the UI library (ios/MousseUI) in its states, grouped by section, on demo route
/// `components` (docs/agent-ui-loop.md). `components/<section>` shows one section; `components/sheet` also opens the
/// sheet. Nothing here talks to a computer; the emoji section reads the core's built-in emoji list.
struct ComponentGallery: View {
    private struct Part: Identifiable {
        let id: String
        let title: String
    }

    private static let parts = [
        Part(id: "buttons", title: "Buttons"), Part(id: "icons", title: "Icon buttons and icons"),
        Part(id: "fields", title: "Text and search fields"), Part(id: "status", title: "Status chips and marks"),
        Part(id: "links", title: "Link chips"),
        Part(id: "lists", title: "Lists"), Part(id: "states", title: "States and loading"),
        Part(id: "progress", title: "Progress"), Part(id: "surfaces", title: "Lit surfaces"),
        Part(id: "composer", title: "Composer"), Part(id: "suggestions", title: "Composer suggestions"),
        Part(id: "emoji", title: "Emoji picker"),
        Part(id: "dictation", title: "Dictation"),
        Part(id: "sheet", title: "Sheet"),
        Part(id: "panel", title: "Detail panel"), Part(id: "faces", title: "Bot faces"), Part(id: "type", title: "Type"),
        Part(id: "home", title: "Home"), Part(id: "messages", title: "Message actions"),
    ]
    private static let faceStates = ["idle", "working", "needs_you", "stuck", "paused", "happy"]
    private static let mousse = FaceLook(appearance: #"{"kind":"mousse","colour":"purple","accessory":"headphones","eyeColour":"white"}"#, state: "idle")
    private static let mouse = FaceLook(appearance: #"{"kind":"mouse","colour":"teal","accessory":"glasses"}"#, state: "idle")

    let section: String?
    @State private var sheetOpen: Bool
    @State private var empty = ""
    @State private var filled = "Studio Mac"
    @State private var search = ""
    @State private var searching = "bots"
    @State private var choice = "Fast"
    @State private var tab = 0
    @State private var open: Set<String> = ["one"]
    @State private var swiped = 0
    @State private var draft = ""
    @State private var words = "Summarise the release notes"
    @FocusState private var composerFocused: Bool
    @State private var emojiDraft = ""
    @State private var emojiSearching = false
    // An in-memory recent row, kept by the core's rule, so the gallery looks the same on every run.
    @State private var emojiRecent = ["😂", "👍", "❤️", "🔥", "🎉", "🙏", "😅", "✅"]
    private static let picture = Bundle.main.resourceURL.flatMap {
        UIImage(contentsOfFile: $0.appendingPathComponent("demo/browser/browser-1.jpg").path)
    }
    @State private var chip = "all"
    @State private var projectChip = "p:trip-planner"
    @State private var homeTab = "threads"
    @State private var picked: Set<String> = ["selected"]
    @State private var replyDraft = "Yes, the second one"
    @State private var replies = 0

    init(section: String?) {
        self.section = section
        _sheetOpen = State(initialValue: section == "sheet")
    }

    var body: some View {
        let shown = Self.parts.filter { section == nil || $0.id == section }
        NavigationView {
            List {
                ForEach(shown.isEmpty ? Self.parts : shown) { part in
                    Section {
                        content(part.id)
                    } header: {
                        SectionLabel(text: part.title)
                    }
                }
            }
            .listStyle(.insetGrouped)
            .mousseList()
            .navigationTitle("Components")
        }
        .navigationViewStyle(.stack)
        .sheet(isPresented: $sheetOpen) { sheet }
    }

    @ViewBuilder private func content(_ id: String) -> some View {
        switch id {
        case "buttons": buttons
        case "icons": icons
        case "fields": fields
        case "status": statuses
        case "links": linkChips
        case "lists": lists
        case "states": states
        case "progress": progress
        case "surfaces": surfaces
        case "composer": composers
        case "suggestions": suggestions
        case "emoji": emoji
        case "dictation": dictation
        case "sheet":
            Button { sheetOpen = true } label: {
                HStack(spacing: 8) {
                    IconView(icon: MousseIcons.more, size: 18, color: MousseColor.text)
                    Text("Show sheet")
                }
            }
            .buttonStyle(MousseButtonStyle())
            .plainRow()
        case "panel": panel
        case "faces": faces
        case "type": typeScale
        case "home": home
        case "messages": messageActions
        default: EmptyView()
        }
    }

    private func caption(_ text: String) -> some View {
        Text(text).font(MousseType.caption).foregroundStyle(MousseColor.textMuted).lineLimit(1)
    }

    private var buttons: some View {
        let kinds: [(ButtonKind, String)] = [(.primary, "Primary"), (.neutral, "Neutral"), (.quiet, "Quiet"), (.danger, "Danger")]
        return VStack(spacing: MousseTokens.space2) {
            ForEach(kinds.indices, id: \.self) { index in
                HStack(spacing: MousseTokens.space2) {
                    Button(kinds[index].1) {}.buttonStyle(MousseButtonStyle(kind: kinds[index].0, full: true))
                    Button("\(kinds[index].1), disabled") {}.buttonStyle(MousseButtonStyle(kind: kinds[index].0, full: true)).disabled(true)
                }
            }
            Button {} label: {
                HStack(spacing: 8) {
                    IconView(icon: MousseIcons.plus, size: 18, color: MousseColor.text)
                    Text("With an icon")
                }
            }
            .buttonStyle(MousseButtonStyle(full: true))
        }
        .plainRow()
    }

    @ViewBuilder private var icons: some View {
        HStack(spacing: 0) {
            IconButton(icon: MousseIcons.plus, label: "Add", color: MousseColor.accentText) {}
            IconButton(icon: MousseIcons.back, label: "Back", color: MousseColor.text) {}
            IconButton(icon: MousseIcons.search, label: "Search") {}
            IconButton(icon: MousseIcons.more, label: "More") {}
            IconButton(icon: MousseIcons.close, label: "Close, disabled") {}.disabled(true)
            CopyButton("Copy", text: "Copied from the component gallery")
        }
        .plainRow()
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 72), spacing: MousseTokens.space2)], spacing: MousseTokens.space2) {
            ForEach(MousseIcons.all, id: \.name) { icon in
                VStack(spacing: 2) {
                    IconTile(icon: icon, color: MousseColor.textSecondary)
                    caption(icon.name)
                }
            }
        }
        .plainRow()
    }

    private var fields: some View {
        VStack(alignment: .leading, spacing: MousseTokens.space3) {
            MousseField(label: "Empty") {
                TextField("", text: $empty, prompt: Text("A placeholder").foregroundColor(MousseColor.placeholder))
            }
            MousseField(label: "Filled") { TextField("", text: $filled) }
            MousseField(label: "Disabled") { TextField("", text: .constant("Can’t change this")) }.disabled(true)
            SearchField(label: "Search threads", text: $search)
            SearchField(label: "Search threads", text: $searching)
        }
        .plainRow()
    }

    /// Links in a message as chips (LinkChip): a thread with its state, one the phone can't open, a bot, a computer-only link.
    @ViewBuilder private var linkChips: some View {
        let looks = [
            LinkChipLook(icon: MousseIcons.chat, label: "Fix flaky pairing test", status: "Working", tone: .running),
            LinkChipLook(icon: MousseIcons.chat, label: "Pick a chart library", status: "Needs you", tone: .needsYou),
            LinkChipLook(icon: MousseIcons.chat, label: "Upgrade Gradle to 9", status: "Failed", tone: .danger),
            LinkChipLook(icon: MousseIcons.chat, label: "A very long thread title that keeps going past the chip's width", status: "Done", tone: .success),
            LinkChipLook(icon: MousseIcons.lock, label: "Plusie’s run", status: "Can’t open here", quiet: true),
            LinkChipLook(icon: MousseIcons.offline, label: "Nightly build", status: "Offline", quiet: true),
            LinkChipLook(icon: MousseIcons.bot, label: "Plusie"),
            LinkChipLook(icon: MousseIcons.computer, label: "Mousse Plus sign-up", status: "On computer", quiet: true),
        ]
        VStack(alignment: .leading, spacing: 4) {
            ForEach(looks.indices, id: \.self) { index in LinkChip(look: looks[index], href: "mousse://thread/t-running") {} }
        }
        .plainRow()
    }

    @ViewBuilder private var statuses: some View {
        let tones: [(Tone, String)] = [
            (.neutral, "Neutral"), (.running, "Running"), (.success, "Success"), (.warning, "Warning"),
            (.danger, "Danger"), (.needsYou, "Needs you"), (.accent, "Accent"),
        ]
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 100), alignment: .leading)], alignment: .leading, spacing: MousseTokens.space2) {
            ForEach(tones.indices, id: \.self) { index in StatusChip(text: tones[index].1, tone: tones[index].0) }
        }
        .plainRow()
        let marks = [
            ThreadStatus(label: "Working", tone: .running, icon: nil), ThreadStatus(label: "Needs you", tone: .needsYou, icon: MousseIcons.question),
            ThreadStatus(label: "Waiting", tone: .neutral, icon: MousseIcons.info), ThreadStatus(label: "Paused", tone: .warning, icon: MousseIcons.info),
            ThreadStatus(label: "Done", tone: .success, icon: MousseIcons.check), ThreadStatus(label: "Failed", tone: .danger, icon: MousseIcons.alert),
        ]
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 100), alignment: .leading)], alignment: .leading, spacing: MousseTokens.space2) {
            ForEach(marks.indices, id: \.self) { index in
                HStack(spacing: 5) {
                    StatusMark(status: marks[index])
                    Text(marks[index].label).font(MousseType.footnote).foregroundStyle(marks[index].tone.color)
                }
            }
        }
        .plainRow()
    }

    private static func minutesAgo(_ minutes: Double) -> String {
        ISO8601DateFormatter().string(from: Date().addingTimeInterval(-minutes * 60))
    }

    /// Rows on the list's raised card, as the screens build them, then the same kind of rows in a GroupCard.
    @ViewBuilder private var lists: some View {
        Group {
            HStack(spacing: 12) {
                IconTile(icon: MousseIcons.computer)
                VStack(alignment: .leading, spacing: 4) {
                    Text("Studio Mac").font(MousseType.rowTitle).foregroundStyle(MousseColor.text)
                    StatusChip(text: "Connected", tone: .success)
                }
                Spacer(minLength: 8)
                Chevron()
            }
            .padding(.vertical, 6)
            HStack(spacing: 12) {
                IconTile(icon: MousseIcons.mouse)
                VStack(alignment: .leading, spacing: 3) {
                    Text("Bots").font(MousseType.rowTitle).foregroundStyle(MousseColor.text)
                    Text("Chat with this computer’s bots").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                }
                Spacer(minLength: 8)
                Chevron()
            }
            .padding(.vertical, 6)
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 5) {
                    StatusMark(status: ThreadStatus(label: "Working", tone: .running, icon: nil))
                    Text("Working · \(relativeAge(Self.minutesAgo(5)) ?? "")").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                }
                Text("A row without art, whose title is long enough to wrap onto a second line")
                    .font(MousseType.rowTitle).foregroundStyle(MousseColor.text).lineLimit(2)
            }
            .padding(.vertical, 5)
        }
        .listRowBackground(MousseColor.raised)
        .listRowSeparatorTint(MousseColor.line)
        GroupCard {
            HStack(spacing: 12) {
                IconTile(icon: MousseIcons.folder, color: MousseColor.textSecondary)
                Text("In a GroupCard").font(MousseType.rowTitle).foregroundStyle(MousseColor.text)
                Spacer(minLength: 8)
                Chevron()
            }
            .padding(MousseTokens.space4)
            Rectangle().fill(MousseColor.line).frame(height: 1).padding(.leading, MousseTokens.space4)
            HStack(spacing: 12) {
                IconTile(icon: MousseIcons.chat, color: MousseColor.success)
                Text("Aged \(relativeAge(Self.minutesAgo(60 * 26)) ?? "")").font(MousseType.rowTitle).foregroundStyle(MousseColor.text)
                Spacer(minLength: 8)
            }
            .padding(MousseTokens.space4)
        }
        .plainRow(top: MousseTokens.space2)
    }

    @ViewBuilder private var states: some View {
        StateView(icon: MousseIcons.computer, title: "No paired computers",
                  message: "Pair this phone with Mousse on your computer to open its threads here.", action: "Pair a computer")
            .plainRow()
        StateView(icon: MousseIcons.alert, title: "Couldn’t load threads.", tone: .danger, action: "Try again").plainRow()
        StateView(icon: MousseIcons.offline, title: "Offline", message: "The computer is asleep or off the network.", tone: .warning)
            .plainRow()
        StateView(icon: MousseIcons.mouse, title: "With art", message: "A StateView can show any art in place of its icon.") {
            FaceView(layers: Self.layers("mousse", "idle"), look: Self.mousse, size: MousseTokens.faceHero)
        }
        .plainRow()
        SkeletonRows(count: 2).plainRow()
        SkeletonRows(count: 2, leading: false).plainRow()
    }

    @ViewBuilder private var progress: some View {
        HStack(spacing: MousseTokens.space4) {
            Spinner()
            Spinner(size: 20, color: MousseColor.accent)
            WorkingDots()
            WorkingDots(color: MousseColor.textSecondary)
        }
        .plainRow()
        ShimmerText(text: "Working…").plainRow()
    }

    /// The detail panel's parts: the swipe area, section tabs, share bars, a tree, the zoomable picture and the window.
    @ViewBuilder private var panel: some View {
        let sections = ["Now", "Browser", "Limits", "Settings", "About"]
        VStack(alignment: .leading, spacing: MousseTokens.space2) {
            caption("detailPanelSwipe: swipe left on the box")
            Text(swiped == 0 ? "Swipe left here" : "Swiped \(swiped)×").font(MousseType.body).foregroundStyle(MousseColor.text)
                .frame(maxWidth: .infinity, minHeight: 88).background(MousseColor.sunken)
                .clipShape(RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous))
                .detailPanelSwipe(.opens) { swiped += 1 }
            caption("SectionTabs")
            SectionTabs(sections: sections, selected: $tab)
        }
        .plainRow()
        caption("UsageBar: left, low, nearly out, and a share used").plainRow()
        UsageBar(label: "5-hour", share: 62, detail: "Resets in 2 h").plainRow()
        UsageBar(label: "Weekly", share: 24, detail: "Resets Monday").plainRow()
        UsageBar(label: "Opus weekly", share: 6).plainRow()
        UsageBar(label: "Context", share: 45, detail: "90,000 of 200,000", word: "used", rising: true).plainRow()
        caption("TreeRow: nested four deep, then the indent stops").plainRow()
        ForEach(Array([("one", "Write the release notes"), ("two", "Check the changelog"), ("three", "Read the diff"),
                       ("four", "Count the commits"), ("five", "List the authors"), ("six", "Sort them")].enumerated()),
                id: \.offset) { depth, row in
            TreeRow(title: row.1, depth: depth, dot: depth % 2 == 0 ? MousseColor.running : MousseColor.success,
                    expanded: open.contains(row.0), onExpand: { open.formSymmetricDifference([row.0]) }, onOpen: {}) {
                Text("Working · 4 min").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
            }
            .plainRow()
        }
        if let picture = Self.picture {
            VStack(alignment: .leading, spacing: MousseTokens.space2) {
                caption("ZoomableFrame: pinch or double-tap")
                ZoomableFrame(picture: picture, label: "A browser picture")
                    .aspectRatio(picture.size.width / max(picture.size.height, 1), contentMode: .fit)
                caption("PictureWindow: drag it to a corner")
                PictureWindow(title: "Release notes · GitHub", picture: picture, live: true, description: "A browser, live",
                              openLabel: "Open", closeLabel: "Close", open: {}, close: {})
                    .frame(height: 240).background(MousseColor.sunken)
                    .clipShape(RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous))
            }
            .plainRow()
        }
    }

    private static let steer = Suggestion(key: "steer", title: "/steer", detail: "Inject guidance mid-turn",
                                          icon: MousseIcons.steer, hint: "<prompt>")

    /// The composer empty, typing (emoji and the mic stepped aside) and with attachments, the send button's kinds, the
    /// paperclip's rows, and an empty thread's mark.
    @ViewBuilder private var composers: some View {
        let emoji = IconButton(icon: MousseIcons.smile, label: "Emoji") {}
        VStack(alignment: .leading, spacing: MousseTokens.space2) {
            caption("Empty: emoji, the field, the paperclip and the mic, and the quiet send circle beside it")
            MessageComposer(text: $draft, focused: $composerFocused) { EmptyView() } leading: { emoji } trailing: {
                IconButton(icon: MousseIcons.paperclip, label: "Attach") {}
                MicButton(listening: false) {}
            } action: {
                SendButton(kind: .send, ready: false, busy: false) {}
            } bottom: { EmptyView() }
            caption("Typing: emoji and the mic have stepped aside")
            MessageComposer(text: .constant("Summarise the release notes"), focused: $composerFocused) {
                EmptyView()
            } leading: {
                Tucked(hidden: true, slide: 12, rest: MousseTokens.space4) { emoji }
            } trailing: {
                IconButton(icon: MousseIcons.paperclip, label: "Attach") {}
                Tucked(hidden: true) { MicButton(listening: false) {} }
            } action: {
                SendButton(kind: .send, ready: true, busy: false) {}
            } bottom: { EmptyView() }
            caption("A picture and a file waiting, with words")
            MessageComposer(text: $words, focused: $composerFocused) {
                AttachmentRow {
                    AttachmentChip(name: "Photo", removable: true) {}
                    AttachmentChip(name: "release-notes.pdf", removable: true, file: true, detail: "214 KB") {}
                }
            } leading: { emoji } trailing: {
                IconButton(icon: MousseIcons.paperclip, label: "Attach") {}
                MicButton(listening: false) {}
            } action: {
                SendButton(kind: .send, ready: true, busy: false) {}
            } bottom: { EmptyView() }
            caption("Stop while a turn runs, Queue, Retry, sending, and Done while dictating")
            HStack(spacing: MousseTokens.space2) {
                SendButton(kind: .stop, ready: true, busy: false) {}
                SendButton(kind: .queue, ready: true, busy: false) {}
                SendButton(kind: .retry, ready: true, busy: false) {}
                SendButton(kind: .send, ready: true, busy: true) {}
                SendButton(kind: .done, ready: true, busy: false) {}
            }
            caption("The paperclip's sheet, on a computer that doesn't take files yet")
            AttachOptions(options: [
                AttachOption(icon: MousseIcons.image, title: "Photos") {},
                AttachOption(icon: MousseIcons.camera, title: "Camera") {},
                AttachOption(icon: MousseIcons.file, title: "Files", detail: "Your computer doesn’t accept files from phones yet.",
                             enabled: false) {},
            ]) { _ in }
            caption("An empty thread's mark: drawn in, swaying, and filling as the draft grows")
            HStack(spacing: MousseTokens.space4) {
                AnimatedMousseMark(fill: 0)
                AnimatedMousseMark(fill: 0.45)
                AnimatedMousseMark(fill: 1)
            }
            .padding(.vertical, MousseTokens.space2)
        }
        .plainRow()
    }

    @ViewBuilder private var suggestions: some View {
        ComposerSuggestions(sections: [
            SuggestionSection(title: "Recent", items: [Self.steer]),
            SuggestionSection(title: "Commands", items: [
                Suggestion(key: "stop", title: "/stop", detail: "Stop the running turn", icon: MousseIcons.stop),
            ]),
            SuggestionSection(title: "Skills", items: [
                Suggestion(key: "review", title: "review", detail: "Review a pull request in one pass", icon: MousseIcons.skill,
                           badge: "Project"),
            ]),
            SuggestionSection(title: "Files", items: [
                Suggestion(key: "file", title: "docs/release.md", icon: MousseIcons.file, tint: MousseColor.textSecondary),
            ]),
        ]) { _ in }
        .plainRow()
        ComposerSuggestions(sections: [], loading: true) { _ in }.plainRow()
        ComposerSuggestions(sections: [], note: "Nothing matches. Send it as a message.") { _ in }.plainRow()
        ComposerSuggestions(sections: [], note: "Couldn’t load commands. The computer is offline.", noteTone: .danger) { _ in }
            .plainRow()
        ComposerHint(item: Self.steer) {}.plainRow()
    }

    /// The emoji picker on the real list (what this iOS draws), with a recent row to start from.
    @ViewBuilder private var emoji: some View {
        let groups = EmojiCatalog.groups
        let shown = [EmojiCatalog.recent(emojiRecent)].compactMap { $0 } + groups
        let rounded = RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous)
        Text("Full: \(groups.reduce(0) { $0 + $1.items.count }) emoji this iPhone draws (Emoji \(EmojiCatalog.emojiVersion, specifier: "%.1f")). Tap one, hold backspace, tap a tab or search")
            .font(MousseType.caption).foregroundStyle(MousseColor.textMuted)
            .plainRow()
        Text(emojiDraft.isEmpty ? "Picks show here" : emojiDraft)
            .font(MousseType.body).foregroundStyle(emojiDraft.isEmpty ? MousseColor.placeholder : MousseColor.text)
            .lineLimit(1).frame(maxWidth: .infinity, alignment: .leading).padding(12)
            .background(MousseColor.raised, in: rounded)
            .plainRow()
        EmojiPicker(groups: shown, searching: emojiSearching,
                    height: emojiSearching ? EmojiPickerMetrics.searchingHeight : 320,
                    onPick: { item in
                        emojiDraft += item.emoji
                        emojiRecent = emojiRecentAfter(recent: emojiRecent, picked: item.emoji)
                    },
                    onBackspace: { if !emojiDraft.isEmpty { emojiDraft.removeLast() } },
                    onSearchFocus: { emojiSearching = $0 },
                    search: { EmojiCatalog.search($0) })
            .clipShape(rounded)
            .plainRow()
        caption("Searching, with a query and no keyboard").plainRow()
        EmojiPicker(groups: shown, searching: true, height: EmojiPickerMetrics.searchingHeight, onPick: { _ in },
                    onBackspace: {}, onSearchFocus: { _ in }, search: { EmojiCatalog.search($0) }, initialQuery: "heart")
            .clipShape(rounded)
            .plainRow()
        EmojiPicker(groups: shown, searching: true, height: EmojiPickerMetrics.searchingHeight, onPick: { _ in },
                    onBackspace: {}, onSearchFocus: { _ in }, search: { EmojiCatalog.search($0) }, initialQuery: "zzz qq")
            .clipShape(rounded)
            .plainRow()
    }

    /// Recent loudness for the still pictures: quiet, then a voice.
    private static let sampleLevels = LevelMeter.preview((0..<LevelMeter.waveBars).map { i in
        i < 5 ? 0.03 * Float(i) : 0.2 + 0.7 * abs(sin(Float(i) * 0.7) * cos(Float(i) * 0.23))
    })

    @ViewBuilder private var dictation: some View {
        // Live first, so the UI walk's tap on "Dictate" finds it.
        DictationDemo().plainRow()
        caption("MicButton: idle, listening and disabled").plainRow()
        HStack {
            MicButton(listening: false) {}
            MicButton(listening: true) {}
            MicButton(listening: false, enabled: false) {}
        }
        .plainRow()
        caption("ListeningBar, then finishing after Done").plainRow()
        ForEach([false, true], id: \.self) { finishing in
            ListeningBar(seconds: finishing ? 83 : 7, meter: Self.sampleLevels, onCancel: {}, onDone: {}, finishing: finishing)
                .padding(4)
                .lit(RoundedRectangle(cornerRadius: MousseTokens.radiusComposer, style: .continuous), kind: .composer)
                .plainRow()
        }
        caption("Messages").plainRow()
        ForEach([dictationMessage(.permissionDenied), dictationMessage(.unavailable), dictationMessage(.noSpeech)], id: \.self) {
            Text($0).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary).plainRow()
        }
    }

    @ViewBuilder private var surfaces: some View {
        Text("Card (lit)").font(MousseType.body).foregroundStyle(MousseColor.text)
            .frame(maxWidth: .infinity, minHeight: 32, alignment: .leading).padding(MousseTokens.space4)
            .lit(RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous))
            .plainRow()
        Text("litCard()").font(MousseType.body).foregroundStyle(MousseColor.text)
            .frame(maxWidth: .infinity, alignment: .leading).litCard()
            .plainRow()
        Text("mousseCard()").font(MousseType.body).foregroundStyle(MousseColor.text)
            .frame(maxWidth: .infinity, alignment: .leading).mousseCard()
            .plainRow()
        Text("Composer").font(MousseType.body).foregroundStyle(MousseColor.placeholder)
            .frame(maxWidth: .infinity, minHeight: 24, alignment: .leading).padding(MousseTokens.space4)
            .lit(RoundedRectangle(cornerRadius: MousseTokens.radiusComposer, style: .continuous), kind: .composer)
            .plainRow()
        HStack(spacing: MousseTokens.space3) {
            Text("Pill").font(MousseType.subhead).foregroundStyle(MousseColor.text)
                .padding(.horizontal, 14).padding(.vertical, 8).lit(Capsule(), kind: .pill)
            Circle().fill(sendGradient).frame(width: MousseTokens.sendButton, height: MousseTokens.sendButton)
                .overlay(IconView(icon: MousseIcons.send, size: 18, color: MousseColor.onAccent))
            caption("sendGradient")
        }
        .plainRow()
        Text("Selected band").font(MousseType.body).foregroundStyle(MousseColor.text)
            .frame(maxWidth: .infinity, minHeight: 24, alignment: .leading)
            .padding(.horizontal, MousseTokens.space3).padding(.vertical, 12)
            .selectedBand(RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
            .plainRow()
    }

    private var sheet: some View {
        NavigationView {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 2) {
                    SectionLabel(text: "ChoiceRows and SheetNotes on the lit sheet")
                        .padding(.leading, MousseTokens.space4).padding(.top, MousseTokens.space2).padding(.bottom, 6)
                    ChoiceRow(title: "Fast", detail: "Quick answers", selected: choice == "Fast", icon: MousseIcons.sparkle) { choice = "Fast" }
                    ChoiceRow(title: "Thorough", detail: "Slower and more careful", selected: choice == "Thorough", icon: MousseIcons.code) {
                        choice = "Thorough"
                    }
                    ChoiceRow(title: "Unavailable", detail: "Disabled", icon: MousseIcons.lock) {}.disabled(true)
                    SheetNote(text: "A quiet note inside a sheet.")
                    SheetNote(text: "A refusal, in the danger tone.", tone: .danger)
                }
                .padding(.vertical, MousseTokens.space2)
            }
            .mousseSheetSurface()
            .navigationTitle("Pick a model")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .navigationBarTrailing) {
                    Button("Close") { sheetOpen = false }.font(MousseType.subhead).foregroundStyle(MousseColor.accentText)
                }
            }
        }
        .navigationViewStyle(.stack)
    }

    /// The happy pose is shown through `happy`, which swaps the idle layers for the happy ones.
    private static func layers(_ kind: String, _ state: String) -> [String] {
        let s = state == "happy" ? "idle" : state
        return kind == "mousse"
            ? ["mousse-\(s)-body-purple.webp", "mousse-\(s)-acc-headphones.webp", "mousse-\(s)-eyes-round-white.webp"]
            : ["mouse-\(s)-body-teal.webp", "mouse-\(s)-eyes-dot.webp", "mouse-\(s)-acc-glasses.webp"]
    }

    private var faces: some View {
        let rows: [(String, String, Bool)] = [
            ("Mousse, layers", "mousse", false), ("Mouse, layers", "mouse", false),
            ("Mousse, flat", "mousse", true), ("Mouse, flat", "mouse", true),
        ]
        return VStack(alignment: .leading, spacing: MousseTokens.space2) {
            ForEach(rows.indices, id: \.self) { row in
                let (title, kind, flat) = rows[row]
                caption(title)
                HStack(spacing: 0) {
                    ForEach(Self.faceStates.indices, id: \.self) { index in
                        let state = Self.faceStates[index]
                        VStack(spacing: 2) {
                            FaceView(layers: flat ? [] : Self.layers(kind, state),
                                     look: (kind == "mousse" ? Self.mousse : Self.mouse).with(state: state),
                                     seed: Int32(index), label: "\(title), \(state)", happy: state == "happy")
                            Text(state.replacingOccurrences(of: "_", with: " ")).font(MousseType.caption)
                                .foregroundStyle(MousseColor.textMuted).multilineTextAlignment(.center)
                        }
                        .frame(maxWidth: .infinity)
                    }
                }
            }
            HStack(spacing: MousseTokens.space4) {
                FaceView(layers: Self.layers("mousse", "idle"), look: Self.mousse, size: MousseTokens.faceHero, label: "Hero face")
                VStack(alignment: .leading, spacing: 4) {
                    caption("faceHero, live")
                    HStack(spacing: MousseTokens.space2) {
                        FaceView(layers: Self.layers("mouse", "working"), look: Self.mouse, size: MousseTokens.faceMessage, motion: .blink)
                        caption("Blink")
                        FaceView(layers: Self.layers("mouse", "working"), look: Self.mouse, size: MousseTokens.faceMessage, motion: .still)
                        caption("Still")
                    }
                }
            }
        }
        .plainRow()
    }

    private static let chips = [
        FilterChip(key: "all", label: "All"), FilterChip(key: "unread", label: "Unread", count: 2),
        FilterChip(key: "needs", label: "Needs you", count: 1), FilterChip(key: "working", label: "Working", count: 3),
        FilterChip(key: "p:mousse-mobile", label: "mousse-mobile"), FilterChip(key: "p:dashboard", label: "dashboard"),
        FilterChip(key: "p:blog", label: "blog"), FilterChip(key: "p:trip-planner", label: "trip-planner"),
    ]

    private static func msAgo(_ minutes: Double, from now: Int64) -> Int64 { now - Int64(minutes * 60_000) }

    /// One chat row of the home in a state: its avatar, status line and marks as the home builds them. A long press
    /// selects; while any row is selected a tap does too.
    private func chatRow(_ key: String, _ title: String, time: String?, status: ThreadStatus?, place: String,
                         monogram: String = "", hue: Int?, unread: Bool = false, pinned: Bool = false,
                         dimmed: Bool = false) -> some View {
        ChatRow(title: title, time: time, timeAccent: unread, dimmed: dimmed, selected: picked.contains(key),
                onClick: { if !picked.isEmpty { toggle(key) } }, onLongClick: { toggle(key) }) {
            ProjectAvatar(monogram: monogram, hue: hue)
        } line: {
            if let status {
                StatusMark(status: status)
                Text(status.label).font(MousseType.callout).foregroundStyle(status.tone.color).fixedSize().padding(.leading, 5)
                Text(" · ").font(MousseType.callout).foregroundStyle(MousseColor.textMuted).fixedSize()
            }
            RowLine(text: place)
        } trailing: {
            HStack(spacing: 6) {
                if pinned { IconView(icon: MousseIcons.pin, size: 16, color: MousseColor.textMuted) }
                if unread { UnreadBadge() }
            }
        }
        .listRowInsets(EdgeInsets())
        .listRowBackground(MousseColor.canvas)
    }

    private func toggle(_ key: String) {
        if picked.contains(key) { picked.remove(key) } else { picked.insert(key) }
    }

    private static func timeWords(_ now: Int64) -> [String] {
        let ago = { (minutes: Double) in msAgo(minutes, from: now) }
        return [
            "ageOf: " + [0.2, 5, 180, 60 * 24 * 2, 60 * 24 * 30].map { ageOf(ago($0), now: now) ?? "" }.joined(separator: " · "),
            "agoWords: " + [agoWords(ago(0.2), now: now), agoWords(ago(5), now: now), agoWords(ago(60 * 24 * 30), now: now),
                            agoWords(0, now: now)].joined(separator: " · "),
            "untilWords: " + [-40, -130, -60 * 30].map { untilWords(ago($0), now: now) }.joined(separator: " · "),
            "spanOf: " + [0, 5, 120, 80].map { spanOf(ago($0), now: now) }.joined(separator: " · "),
        ]
    }

    /// The home's pieces (MousseUI's MousseHome.swift) in their states.
    @ViewBuilder private var home: some View {
        HomeTitleBar(title: "Mousse") {
            IconButton(icon: MousseIcons.settings, label: "Settings", color: MousseColor.text) {}
        }
        .listRowInsets(EdgeInsets()).listRowBackground(MousseColor.canvas)
        SelectionBar(count: picked.count, onClose: { picked = [] }) {
            IconButton(icon: MousseIcons.pin, label: "Pin", color: MousseColor.text) {}
            IconButton(icon: MousseIcons.archive, label: "Archive", color: MousseColor.text) {}.disabled(true).opacity(0.4)
        }
        .listRowInsets(EdgeInsets()).listRowBackground(MousseColor.chrome)
        VStack(alignment: .leading, spacing: MousseTokens.space2) {
            caption("FilterChipRow: All, then a project chosen off screen").padding(.horizontal, MousseTokens.space4)
            FilterChipRow(chips: Self.chips, selected: chip) { chip = $0 }
            FilterChipRow(chips: Self.chips, selected: projectChip) { projectChip = $0 }
        }
        .listRowInsets(EdgeInsets(top: 8, leading: 0, bottom: 8, trailing: 0)).listRowBackground(MousseColor.canvas)
        HStack(spacing: MousseTokens.space2) {
            ForEach(0..<6, id: \.self) { hue in
                ProjectAvatar(monogram: ["MM", "DA", "BL", "TP", "MS", "BA"][hue], hue: hue, size: 38)
            }
            ProjectAvatar(monogram: "", hue: nil, size: 38)
        }
        .plainRow()
        HStack(spacing: MousseTokens.space3) {
            UnreadBadge()
            UnreadBadge(count: 3)
            UnreadBadge(count: 42)
            UnreadBadge(count: 1200)
            caption("dot, 3, 42, 999+")
        }
        .plainRow()
        let now = nowMs()
        chatRow("plain", "Rename the settings keys", time: ageOf(Self.msAgo(60 * 26, from: now), now: now), status: nil,
                place: "mousse · Studio Mac", monogram: "MO", hue: 0, pinned: true)
        chatRow("working", "Fix flaky pairing test", time: ageOf(Self.msAgo(1, from: now), now: now),
                status: ThreadStatus(label: "Working \(spanOf(Self.msAgo(80, from: now), now: now))", tone: .running, icon: nil),
                place: "mousse-net · Studio Mac", monogram: "MN", hue: 1)
        chatRow("unread", "Explain the release pipeline", time: "2m",
                status: ThreadStatus(label: "Done", tone: .success, icon: MousseIcons.check), place: "mousse-mobile · Studio Mac",
                monogram: "MM", hue: 2, unread: true)
        chatRow("selected", "Pick a chart library", time: "9m",
                status: ThreadStatus(label: "Needs you", tone: .needsYou, icon: MousseIcons.question),
                place: "dashboard · Studio Mac", monogram: "DA", hue: 3)
        chatRow("dimmed", "Rotate backup snapshots", time: "5h", status: nil, place: "backups · Home server", monogram: "BA",
                hue: 4, dimmed: true)
        chatRow("none", "A thread outside any project, with a title long enough to end in an ellipsis", time: "3d", status: nil,
                place: "No project · Travel laptop", hue: nil)
        ArchivedRow(count: 12) {}.listRowInsets(EdgeInsets()).listRowBackground(MousseColor.canvas)
        HStack(spacing: MousseTokens.space4) {
            MousseFab(icon: MousseIcons.plus, label: "New thread") {}
            VStack(alignment: .leading, spacing: 4) {
                caption("MousseFab")
                Label { Text("Archive") } icon: { Image(uiImage: MousseIcons.archive.image()) }
                    .font(MousseType.callout).foregroundStyle(MousseColor.text)
                caption("MousseIcon.image() in a Label")
            }
        }
        .plainRow(top: MousseTokens.space3, bottom: MousseTokens.space3)
        BottomTabs(tabs: [
            HomeTab(key: "threads", label: "Threads", icon: MousseIcons.chat, badge: 4),
            HomeTab(key: "bots", label: "Bots", icon: MousseIcons.mouse, badge: 120),
            HomeTab(key: "usage", label: "Usage", icon: MousseIcons.gauge),
        ], selected: homeTab) { homeTab = $0 }
        .listRowInsets(EdgeInsets()).listRowBackground(MousseColor.chrome)
        VStack(alignment: .leading, spacing: MousseTokens.space3) {
            ForEach([80.0, 20.0, 6.0], id: \.self) { left in
                VStack(alignment: .leading, spacing: 6) {
                    caption("ShareMeter, \(Int(left))% left")
                    ShareMeter(left: left)
                }
            }
            caption("Hairline, then inset")
            Hairline()
            Hairline(inset: MousseTokens.space6)
        }
        .plainRow(top: MousseTokens.space3, bottom: MousseTokens.space3)
        BrandEmpty(title: "What should we build?", message: "Start a thread in any project on any of your computers.",
                   action: "New thread")
            .plainRow()
        BrandEmpty(title: "No bots yet", message: "With art in place of the mark.") {
            FaceView(layers: Self.layers("mousse", "idle"), look: Self.mousse, size: 88)
        }
        .plainRow()
        EveryNow { now in
            VStack(alignment: .leading, spacing: 4) {
                ForEach(Self.timeWords(now), id: \.self) { line in
                    Text(line).font(MousseType.caption).foregroundStyle(MousseColor.textMuted)
                }
            }
        }
        .plainRow()
    }

    /// Message actions (MousseUI's MessageActions.swift): the selection bar with one and several messages and its menu,
    /// the quoted message above the composer, a reply's quote in the transcript, the Read aloud bar, and a message that a
    /// swipe to the right quotes.
    @ViewBuilder private var messageActions: some View {
        let tint = MousseColor.text
        SelectionBar(count: 1, onClose: {}, overflow: [BarAction(icon: MousseIcons.textSelect, label: "Select text") {}]) {
            IconButton(icon: MousseIcons.reply, label: "Reply", color: tint) {}
            IconButton(icon: MousseIcons.copy, label: "Copy", color: tint) {}
            IconButton(icon: MousseIcons.speaker, label: "Read aloud", color: tint) {}
            IconButton(icon: MousseIcons.share, label: "Share", color: tint) {}
        }
        .listRowInsets(EdgeInsets()).listRowBackground(MousseColor.chrome)
        SelectionBar(count: 3, onClose: {}) {
            IconButton(icon: MousseIcons.copy, label: "Copy", color: tint) {}
            IconButton(icon: MousseIcons.share, label: "Share", color: tint) {}
        }
        .listRowInsets(EdgeInsets()).listRowBackground(MousseColor.chrome)
        SelectionBar(count: 0, onClose: {}, title: "Select text", closeLabel: "Done") { EmptyView() }
            .listRowInsets(EdgeInsets()).listRowBackground(MousseColor.chrome)
        VStack(alignment: .leading, spacing: MousseTokens.space2) {
            MessageComposer(text: $replyDraft, focused: $composerFocused) {
                ReplyPreviewBar(title: "Replying to Plusie’s message", snippet: "Both builds passed. Android took 6 minutes, iOS 9.") {}
            } leading: {
                Spacer().frame(width: 12)
            } trailing: { EmptyView() } action: {
                SendButton(kind: .send, ready: true, busy: false) {}
            } bottom: { EmptyView() }
            ReplyQuote(title: "Plusie", snippet: "Both builds passed. Android took 6 minutes, iOS 9.") {}
            ReplyQuote(title: nil, snippet: "The Android half could move to CI later.") {}
            ReplyQuote(title: nil, snippet: "This message was removed.")
            caption("Swipe the message right to reply")
        }
        .plainRow(top: MousseTokens.space3, bottom: MousseTokens.space3)
        SwipeToReply(enabled: true, onReply: { replies += 1 }) {
            Text(replies == 0 ? "A message to swipe" : "Replied \(replies) times").font(MousseType.body).foregroundStyle(tint)
                .frame(maxWidth: .infinity, alignment: .leading).padding(MousseTokens.space4)
        }
        .listRowInsets(EdgeInsets()).listRowBackground(MousseColor.canvas)
        SpeechBar(title: "Three things: the NDK and a JDK on the runner…", speaking: true, onPauseResume: {}, onStop: {})
            .listRowInsets(EdgeInsets()).listRowBackground(MousseColor.chrome)
        SpeechBar(title: "Three things: the NDK and a JDK on the runner…", speaking: false, onPauseResume: {}, onStop: {})
            .listRowInsets(EdgeInsets()).listRowBackground(MousseColor.chrome)
    }

    private var typeScale: some View {
        let styles: [(String, Font)] = [
            ("largeTitle", MousseType.largeTitle), ("title", MousseType.title), ("headline", MousseType.headline),
            ("rowTitle", MousseType.rowTitle), ("body", MousseType.body), ("bodyStrong", MousseType.bodyStrong),
            ("callout", MousseType.callout), ("subhead", MousseType.subhead), ("footnote", MousseType.footnote),
            ("caption", MousseType.caption), ("code", MousseType.code), ("codeSmall", MousseType.codeSmall),
        ]
        return VStack(alignment: .leading, spacing: 4) {
            ForEach(styles.indices, id: \.self) { index in
                Text(styles[index].0).font(styles[index].1).foregroundStyle(MousseColor.text)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .plainRow()
    }
}

/// The gallery's live dictation: a composer-like box on `\.dictationSource` (the demo's fake, or the phone's
/// recognizer with `-dictation os`).
private struct DictationDemo: View {
    @Environment(\.dictationSource) private var makeSource
    @StateObject private var dictation = Dictation()
    @State private var typed = ""

    var body: some View {
        VStack(alignment: .leading, spacing: MousseTokens.space2) {
            Text("Live: tap the mic, then Done or Cancel")
                .font(MousseType.caption).foregroundStyle(MousseColor.textMuted)
            VStack(spacing: 0) {
                Group {
                    if dictation.listening {
                        (Text(typed) + Text(typed.isEmpty || dictation.partial.isEmpty ? "" : " ")
                            + Text(dictation.partial).foregroundColor(MousseColor.textSecondary))
                            .font(MousseType.body).foregroundStyle(MousseColor.text)
                    } else {
                        TextField("Message", text: $typed).font(MousseType.body).foregroundStyle(MousseColor.text)
                    }
                }
                .frame(maxWidth: .infinity, minHeight: 24, alignment: .leading)
                .padding(.horizontal, 14)
                .padding(.vertical, 12)
                if dictation.listening {
                    DictationListeningBar(dictation: dictation, withDone: true).padding(4)
                } else {
                    HStack {
                        Spacer()
                        MicButton(listening: false, action: dictation.start)
                    }
                    .padding(4)
                }
            }
            .lit(RoundedRectangle(cornerRadius: MousseTokens.radiusComposer, style: .continuous), kind: .composer)
            if let message = dictation.message {
                Text(message).font(MousseType.footnote).foregroundStyle(MousseColor.danger)
            }
        }
        .onAppear {
            if dictation.source == nil { dictation.source = makeSource() }
            dictation.onText = { text in
                typed = [typed.trimmingCharacters(in: .whitespaces), text].filter { !$0.isEmpty }.joined(separator: " ")
            }
        }
    }
}
