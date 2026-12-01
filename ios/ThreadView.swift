import SwiftUI

struct ThreadView: View {
    let sessions: MobileSessions
    let computer: String
    var computerName = ""
    let thread: MobileThreadRow
    /// Opens the new-thread sheet, for the composer's `/new`.
    var newThread: (() -> Void)? = nil
    @Environment(\.coreObjects) private var core
    @State private var state: MobileConversation?
    @State private var watcher: MobileThread?
    @State private var failed = false
    @State private var positioned = false
    /// Pictures load after the transcript is placed and grow it; until this time each one keeps the end in view.
    @State private var settleUntil = Date.distantPast
    @State private var picturesShown = 0
    @State private var repliesParsed = 0
    @State private var composer: MobileComposer?
    @State private var composing = false
    @State private var outbox: MobileOutbox?
    @State private var media: MobileThreadMedia?
    @State private var applets: MobileApplets?
    @State private var expanded: String?
    @State private var fullText: String?
    @State private var fullTextMissing = false
    @State private var openSteps: Set<String> = []
    @State private var showingFiles = false
    /// The thread's model, effort and access, for the title bar's controls and an empty thread's welcome.
    @State private var settings: ThreadSettings?
    @State private var settingsOpen = false
    /// The draft's length, for the empty thread's mark; only the mark watches it.
    @State private var draft = DraftLength()
    /// Message actions (ChatMessageActions.swift): the selection, the phone's voice, the reply being written and the
    /// message a reply's quote just went to.
    @StateObject private var selection = MessageSelection()
    @StateObject private var voice = ReadAloud()
    @State private var replying: ReplyDraft?
    @State private var flash: String?
    @Environment(\.messageActionsStart) private var actionsStart

    private var confirmed: [String] { state?.messages.flatMap(\.sendKeys) ?? [] }
    private var outgoing: [MobileOutgoing] {
        let observed = outbox
        let latest = composer?.currentOutbox()
        let snapshot = (latest?.revision ?? 0) > (observed?.revision ?? 0) ? latest : observed
        return visibleOutgoing(rows: snapshot?.rows ?? [], confirmed: confirmed)
    }

    private func confirmOutgoing() {
        composer?.confirmOutgoing(confirmed: confirmed)
    }

    private var workspace: MobileWorkspace {
        core.workspace(sessions, computer: computer, thread: thread.id)
    }

    /// A loaded thread with nothing in it yet: the welcome shows instead of the transcript.
    private func isEmpty(_ state: MobileConversation) -> Bool {
        state.loaded && state.messages.isEmpty && outgoing.isEmpty && !state.hasEarlier && state.requests.isEmpty &&
            state.failure == nil
    }

    var body: some View {
        Group {
            if let state, isEmpty(state) {
                // The welcome takes taps for its controls, so the empty transcript isn't laid over it.
                ThreadWelcome(thread: thread.id, draft: draft, settings: settings, state: state)
            } else {
                transcript
            }
        }
        .onChange(of: confirmed) { _ in confirmOutgoing() }
        .onChange(of: outbox?.revision) { _ in confirmOutgoing() }
        .task(id: state?.revision) {
            // Replies are parsed off the main thread ahead of drawing, newest first.
            guard let messages = state?.messages else { return }
            await MarkdownCache.warm(messages.reversed().lazy.filter { $0.role == "assistant" }.prefix(80).map(\.text))
        }
        .task(id: composer.map(ObjectIdentifier.init)) {
            if let composer {
                await watchOutbox(composer) { outbox = $0 }
            }
        }
        .task(id: settings.map(ObjectIdentifier.init)) { await settings?.watchCatalog() }
        .safeAreaInset(edge: .bottom) {
            VStack(spacing: 0) {
                ReadAloudBar(voice: voice)
                if let composer, let state, state.loaded, let settings {
                    WatchingSettings(settings: settings) { watched in
                        ThreadComposer(
                            composer: composer,
                            working: state.working,
                            controls: watcher?.controls(),
                            runId: state.runId,
                            onFocusChange: { composing = $0 },
                            computer: computer,
                            newThread: newThread,
                            settingsSaving: watched.saving,
                            onDraft: { [draft] in draft.update($0) },
                            reply: replying,
                            onReplyDone: { replying = nil }
                        )
                    }
                }
            }
        }
        // While messages are selected, their bar takes the top bar's place; Close clears the selection.
        .safeAreaInset(edge: .top) {
            if selection.showing {
                MessageSelectionBar(selection: selection, picked: picked, voice: voice, titleOf: { quoteLine(text: $0.text) }) { message in
                    if let row = state?.messages.first(where: { $0.id == message.id }) {
                        replying = threadReply(title: replyTitle(row), text: message.text)
                    }
                }
            }
        }
        .task(id: actionsStart == nil ? nil : state?.messages.last(where: actionable)?.id) {
            guard let messages = state?.messages else { return }
            let newest = messages.filter(actionable).reversed().map { ActionMessage(id: $0.id, text: $0.text) }
            startMessageActions(actionsStart, newest: newest, selection: selection, voice: voice) { message, words in
                guard let row = messages.first(where: { $0.id == message.id }) else { return }
                replying = words.map { quoteReply(title: replyTitle(row), picked: $0) } ?? threadReply(title: replyTitle(row), text: row.text)
            }
        }
        .sheet(isPresented: $settingsOpen) {
            if let settings, let state {
                ThreadSettingsSheet(settings: settings, state: state) { settingsOpen = false }
            }
        }
        .background {
            NavigationLink(isActive: $showingFiles) {
                WorkspaceFilesView(workspace: workspace)
            } label: { EmptyView() }
        }
        .navigationTitle(thread.title)
        .navigationBarTitleDisplayMode(.inline)
        .navigationBarHidden(selection.showing)
        .mousseDetailBar()
        // A link in it opens over it; Back comes back (ThreadLinks.swift).
        .opensThreadLinks(sessions: sessions, computer: computer)
        .toolbar {
            ToolbarItem(placement: .principal) {
                VStack(spacing: 1) {
                    Text(thread.title).font(MousseType.headline).foregroundStyle(MousseColor.text).lineLimit(1)
                    HStack(spacing: 4) {
                        if state?.working == true {
                            Spinner(size: 10, color: MousseColor.running)
                            Text("Working").foregroundStyle(MousseColor.running)
                            if !computerName.isEmpty { Text("·").foregroundStyle(MousseColor.textMuted) }
                        }
                        if !computerName.isEmpty { Text(computerName).foregroundStyle(MousseColor.textSecondary).lineLimit(1) }
                    }
                    .font(MousseType.caption)
                }
                .accessibilityElement(children: .combine)
                .accessibilityAddTraits(.isHeader)
            }
            ToolbarItemGroup(placement: .navigationBarTrailing) {
                // An empty thread shows these controls inline; after its first message they live here.
                if let settings, let state, !isEmpty(state) {
                    ThreadSettingsButton(settings: settings, state: state) { settingsOpen = true }
                }
                IconButton(icon: MousseIcons.folder, label: "Files") { showingFiles = true }
            }
        }
        .task(id: thread.id) {
            composer = core.composer(sessions, computer: computer, thread: thread.id)
            media = core.media(sessions, computer: computer, thread: thread.id)
            applets = core.threadApplets(sessions, computer: computer, thread: thread.id)
            do {
                let reader = try core.thread(sessions, computer: computer, thread: thread.id)
                watcher = reader
                settings = ThreadSettings(controls: reader.controls(), computer: computer)
                defer { reader.stop() }
                await withTaskCancellationHandler {
                    var next = reader.current()
                    while !Task.isCancelled {
                        state = next
                        next = await reader.next(after: next.revision)
                    }
                } onCancel: {
                    reader.stop()
                }
            } catch {
                failed = true
            }
        }
    }

    private var transcript: some View {
        ScrollViewReader { scroll in
            List {
                if let state {
                    if let failure = state.failure {
                        HStack(spacing: 8) {
                            IconView(icon: failure.icon, size: 16, color: failure.tone.color)
                            Text(state.reason ?? failure.label).font(MousseType.footnote).foregroundStyle(MousseColor.text)
                        }
                        .padding(12)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(failure.tone.color.opacity(0.10), in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
                        .plainRow(top: 8)
                    }
                    if !state.loaded && state.failure == nil { TranscriptSkeleton().plainRow() }
                    if state.hasEarlier {
                        HStack {
                            Spacer()
                            Pill(text: "Load earlier messages", icon: MousseIcons.chevronDown) { watcher?.earlier() }
                            Spacer()
                        }
                        .plainRow(top: 8, bottom: 8)
                        .onAppear {
                            if positioned && !state.viewingHistory && state.messages.count > 10 { watcher?.earlier() }
                        }
                    }
                    let list = entries(state)
                    let streaming = streamingId(state, list)
                    ForEach(list) { entry in
                        Group {
                            switch entry.kind {
                            case let .steps(rows):
                                StepGroup(key: entry.id, rows: rows, open: $openSteps,
                                          live: state.working && entry.id == list.last?.id)
                            case let .message(row, index):
                                // A notice from Mousse is never drawn as the person's own message (ThreadNotices.swift).
                                if let notice = row.notice {
                                    NoticeRow(notice: notice)
                                } else {
                                    messageRow(row, index: index, rows: state.messages, streaming: row.id == streaming) { quote in
                                        jump(quote, from: row, scroll: scroll)
                                    }
                                    .onAppear { if !row.sendKeys.isEmpty { sendTrace("host row appeared") } }
                                }
                            }
                        }
                        .plainRow(background: selection.ids.contains(entry.id) || flash == entry.id ? MousseColor.accentTint : .clear)
                        .id(entry.id)
                    }
                    ForEach(outgoing, id: \.id) { OutgoingMessage(row: $0).plainRow(top: 6, bottom: 6) }
                    if let watcher, !state.requests.isEmpty {
                        ThreadRequests(controls: watcher.controls(), state: state).plainRow(top: 8, bottom: 8)
                    }
                    if state.working { WorkingRow().plainRow() }
                    Color.clear.frame(height: 1).id("latest-message").plainRow(top: 0, bottom: 0)
                } else if failed {
                    StateView(icon: MousseIcons.alert, title: "Couldn’t open this thread.", tone: .danger).plainRow()
                } else {
                    TranscriptSkeleton().plainRow()
                }
            }
            .listStyle(.plain)
            .environment(\.defaultMinListRowHeight, 1)
            .environment(\.markdownParsed, { repliesParsed += 1 })
            .mousseList()
            .overlay(alignment: .bottom) {
                if state?.viewingHistory == true {
                    Pill(text: "Back to latest", icon: MousseIcons.arrowDown, raised: true) { watcher?.latest() }
                        .padding(.bottom, 12)
                }
            }
            .mousseKeyboardAnchor(enabled: composing && state?.viewingHistory != true) {
                scroll.scrollTo("latest-message", anchor: .bottom)
            }
            .onChange(of: outgoing.last?.id) { id in
                if id != nil {
                    if state?.viewingHistory == true { watcher?.latest() }
                    scroll.scrollTo("latest-message", anchor: .bottom)
                    settleUntil = Date().addingTimeInterval(4)
                }
            }
            .onChange(of: state?.messages.last?.id) { _ in
                // The computer's copy of a send replaces the pending row; keep the end in view while it settles.
                if Date() < settleUntil && state?.viewingHistory != true { scroll.scrollTo("latest-message", anchor: .bottom) }
            }
            .onChange(of: state?.loaded) { loaded in
                if loaded == true {
                    scroll.scrollTo("latest-message", anchor: .bottom)
                    positioned = true
                    settleUntil = Date().addingTimeInterval(3)
                }
            }
            .onChange(of: state?.requests.count ?? 0) { count in
                // A new question or approval comes into view, as Android's bottom-anchored transcript does.
                if count > 0 && positioned && state?.viewingHistory != true {
                    withAnimation { scroll.scrollTo("latest-message", anchor: .bottom) }
                }
            }
            .onChange(of: picturesShown) { _ in
                if Date() < settleUntil && state?.viewingHistory != true { scroll.scrollTo("latest-message", anchor: .bottom) }
            }
            .onChange(of: repliesParsed) { _ in
                // A long reply parsed off the main thread grows its row; keep the end in view while the transcript settles.
                if Date() < settleUntil && state?.viewingHistory != true { scroll.scrollTo("latest-message", anchor: .bottom) }
            }
            .onChange(of: state?.viewingHistory) { history in
                if history == false { scroll.scrollTo("latest-message", anchor: .bottom) }
            }
            .onAppear {
                // Back from the welcome (the first message went), or opened on a loaded thread: start at the end.
                guard state?.loaded == true else { return }
                scroll.scrollTo("latest-message", anchor: .bottom)
                positioned = true
                settleUntil = Date().addingTimeInterval(3)
            }
        }
    }

    private func entries(_ state: MobileConversation) -> [TranscriptEntry] {
        transcriptEntries(state.messages, held: Set(heldHostRows(rows: state.messages.map(\.sendKeys), outgoing: outgoing).map(Int.init)))
    }

    /// The reply still coming in: the newest entry while the thread works, when it is a reply.
    private func streamingId(_ state: MobileConversation, _ list: [TranscriptEntry]) -> String? {
        guard state.working, case let .message(row, _)? = list.last?.kind, row.role == "assistant" else { return nil }
        return row.id
    }

    /// The selected messages, oldest first, as Copy and Share join them; a shortened one copies its full text.
    private var picked: [ActionMessage] {
        guard let rows = state?.messages else { return [] }
        let reader = media
        return rows.enumerated().filter { selection.ids.contains($0.element.id) }.map { item -> ActionMessage in
            let (index, row) = (item.offset, item.element)
            var full: (() async -> String?)? = nil
            if row.shortened {
                let previous = index > 0 ? rows[index - 1].id : nil
                let next = index + 1 < rows.count ? rows[index + 1].id : nil
                full = { await reader?.fullText(message: row.id, previous: previous, next: next) }
            }
            return ActionMessage(id: row.id, text: row.text, fullText: full)
        }
    }

    /// A reply's quote goes to the message it came from, when that is loaded: the newest earlier one that holds its words.
    private func jump(_ quote: String, from row: MobileMessage, scroll: ScrollViewProxy) {
        guard let messages = state?.messages else { return }
        let before = messages.prefix { $0.id != row.id }.filter { $0.notice == nil && $0.step == nil }
        guard let found = quotedMessage(quote: quote, candidates: before.map(\.text)), Int(found) < before.count else { return }
        let target = before[Int(found)].id
        withAnimation { scroll.scrollTo(target, anchor: .center) }
        flash = target
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 1_200_000_000)
            if flash == target { flash = nil }
        }
    }

    /// A message row with its actions: a long press selects it, a swipe to the right replies, and Select text opens its
    /// words for picking.
    @ViewBuilder private func messageRow(_ row: MobileMessage, index: Int, rows: [MobileMessage], streaming: Bool,
                                         jump: @escaping (String) -> Void) -> some View {
        let text = expanded == row.id ? fullText ?? row.text : row.text
        if actionable(row) {
            SwipeToReply(enabled: !selection.showing, onReply: { replying = threadReply(title: replyTitle(row), text: text) }) {
                messageBody(row, text: text, index: index, rows: rows, streaming: streaming, jump: jump)
            }
            .selectableMessage(selected: selection.ids.contains(row.id), selecting: selection.active,
                               enabled: selection.textOf != row.id) { selection.toggle(row.id) }
        } else {
            messageBody(row, text: text, index: index, rows: rows, streaming: streaming, jump: jump)
        }
    }

    @ViewBuilder private func messageBody(_ row: MobileMessage, text: String, index: Int, rows: [MobileMessage], streaming: Bool,
                                          jump: @escaping (String) -> Void) -> some View {
        let picking = selection.textOf == row.id
        let quote = { (words: String) in
            replying = quoteReply(title: replyTitle(row), picked: words)
            selection.textOf = nil
        }
        switch row.role {
        case "user":
            VStack(alignment: .trailing, spacing: 6) {
                if row.steered { SteerLabel() }
                if !text.isEmpty || row.sender != nil {
                    // A reply's quote (a `>` paragraph, as desktop writes it) shows as a quote that goes to its message.
                    let parts = sentParts(text)
                    SentBubble(sender: row.sender) {
                        if picking {
                            SelectableText(selectableWords(parts: parts), onQuote: quote)
                        } else {
                            VStack(alignment: .leading, spacing: 6) {
                                ForEach(Array(parts.enumerated()), id: \.offset) { _, part in
                                    if part.quote {
                                        ReplyQuote(title: nil, snippet: part.text) { jump(part.text) }
                                    } else {
                                        Text(part.text).font(MousseType.body).foregroundStyle(MousseColor.text)
                                    }
                                }
                            }
                        }
                    }
                }
                details(row, index: index, rows: rows)
            }
            .frame(maxWidth: .infinity, alignment: .trailing)
            // Your messages in a row sit close together, as in a chat.
            .padding(.leading, 48).padding(.top, messageGap(grouped: ownMessage(row) && index > 0 && ownMessage(rows[index - 1]))).padding(.bottom, 2)
        case "assistant":
            VStack(alignment: .leading, spacing: 8) {
                if !text.isEmpty {
                    if picking {
                        SelectableText(selectableWords(markdown: text), onQuote: quote)
                    } else {
                        MarkdownView(text: text, streaming: streaming)
                    }
                }
                // Its links as chips to tap, each with where it goes and how that stands (MessageLinks.swift).
                if !streaming { MessageLinkRows(text: text) }
                details(row, index: index, rows: rows)
            }
            .padding(.vertical, 6)
        default:
            if row.outcome != nil {
                OutcomeRow(row: row, text: text) { details(row, index: index, rows: rows) }
            } else {
                notice(row, text: text, index: index, rows: rows)
            }
        }
    }

    @ViewBuilder private func notice(_ row: MobileMessage, text: String, index: Int, rows: [MobileMessage]) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .top, spacing: 10) {
                IconView(icon: MousseIcons.info, size: 16, color: MousseColor.warning).padding(.top, 2)
                Text(text).font(MousseType.callout).foregroundStyle(MousseColor.text).textSelection(.enabled)
                Spacer(minLength: 0)
            }
            .padding(12)
            .background(MousseColor.warning.opacity(0.10), in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
            details(row, index: index, rows: rows)
        }
        .padding(.vertical, 4)
    }

    @ViewBuilder private func details(_ row: MobileMessage, index: Int, rows: [MobileMessage]) -> some View {
        if row.shortened, let media {
            Button(expanded == row.id ? "Show less" : "Show more") {
                if expanded == row.id {
                    expanded = nil
                    fullText = nil
                } else {
                    expanded = row.id
                    fullText = nil
                    fullTextMissing = false
                }
            }
            .font(MousseType.subhead).foregroundStyle(MousseColor.accentText)
            .buttonStyle(.plain)
            .frame(minHeight: 40)
            if expanded == row.id && fullText == nil {
                Text(fullTextMissing ? "Couldn’t load the full message." : "Loading message…")
                    .font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
            }
            Color.clear.frame(height: 0).task(id: expanded == row.id) {
                guard expanded == row.id, fullText == nil else { return }
                let text = await media.fullText(message: row.id,
                    previous: index > 0 ? rows[index - 1].id : nil,
                    next: index + 1 < rows.count ? rows[index + 1].id : nil)
                guard !Task.isCancelled, expanded == row.id else { return }
                fullText = text
                fullTextMissing = text == nil
            }
        }
        if let media {
            MessageMedia(items: row.media, reader: .thread(media, computer: computer, thread: thread.id), message: row.id) { picturesShown += 1 }
        }
        MessageApplets(applets: row.applets, host: applets, message: row.id)
    }
}

/// How a turn ended early, in desktop's words: its title (Stopped, Interrupted, Provider error…) and what it says. A
/// failure is tinted as an error; a stop or an interruption stays quiet.
private struct OutcomeRow<Details: View>: View {
    let row: MobileMessage
    let text: String
    @ViewBuilder let details: () -> Details

    var body: some View {
        let failed = row.outcome == .failed
        let ink = failed ? MousseColor.danger : MousseColor.textSecondary
        VStack(alignment: .leading, spacing: 2) {
            HStack(alignment: .top, spacing: 10) {
                IconView(icon: failed ? MousseIcons.alert : MousseIcons.stop, size: 16, color: ink).padding(.top, 2)
                VStack(alignment: .leading, spacing: 2) {
                    Text(row.step ?? "").font(MousseType.subhead).foregroundStyle(failed ? MousseColor.danger : MousseColor.text)
                    if !text.isEmpty {
                        Text(text).font(MousseType.callout).foregroundStyle(MousseColor.textSecondary).textSelection(.enabled)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 12).padding(.vertical, 10)
            .background(failed ? MousseColor.danger.opacity(0.10) : MousseColor.pressed,
                        in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
            details()
        }
        .padding(.vertical, 4)
    }
}

/// What the transcript shows: single messages, and runs of steps folded together.
struct TranscriptEntry: Identifiable {
    enum Kind {
        case message(MobileMessage, Int)
        case steps([MobileMessage])
    }
    let id: String
    let kind: Kind
}

func transcriptEntries(_ messages: [MobileMessage], held: Set<Int>) -> [TranscriptEntry] {
    var entries: [TranscriptEntry] = []
    var steps: [MobileMessage] = []
    func flush() {
        if let first = steps.first { entries.append(TranscriptEntry(id: "steps-" + first.id, kind: .steps(steps))) }
        steps = []
    }
    for (index, row) in messages.enumerated() where !held.contains(index) && !row.hidden {
        // A turn's outcome (stopped, interrupted, failed) is a message of its own, never folded into the steps.
        if row.step != nil && row.outcome == nil {
            steps.append(row)
        } else {
            flush()
            entries.append(TranscriptEntry(id: row.id, kind: .message(row, index)))
        }
    }
    flush()
    return entries
}

/// Desktop's step rows: one muted line each, folded into a count when there are many.
private struct StepGroup: View {
    let key: String
    let rows: [MobileMessage]
    @Binding var open: Set<String>
    let live: Bool

    var body: some View {
        let folded = rows.count > 3 && !open.contains(key)
        VStack(alignment: .leading, spacing: 0) {
            if rows.count > 3 {
                Button { toggle(key) } label: {
                    HStack(spacing: 4) {
                        Text("\(rows.count) steps").font(MousseType.callout).foregroundStyle(MousseColor.textMuted)
                        IconView(icon: MousseIcons.chevronRight, size: 14, color: MousseColor.textMuted)
                            .rotationEffect(.degrees(folded ? 0 : 90))
                        Rectangle().fill(MousseColor.line).frame(height: 1).padding(.leading, 6)
                    }
                    .frame(minHeight: 40)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(folded ? "Show \(rows.count) steps" : "Hide steps")
            }
            let shown = folded ? (live ? Array(rows.suffix(1)) : []) : rows
            ForEach(shown, id: \.id) { row in
                StepRow(row: row, open: open.contains(row.id), active: live && row.id == rows.last?.id) { toggle(row.id) }
            }
        }
        .padding(.vertical, 2)
    }

    private func toggle(_ id: String) {
        if open.contains(id) { open.remove(id) } else { open.insert(id) }
    }
}

private struct StepRow: View {
    let row: MobileMessage
    let open: Bool
    let active: Bool
    let toggle: () -> Void

    var body: some View {
        let step = row.step ?? ""
        let icon = step == "Thinking" ? MousseIcons.sparkle : step == "Warning" ? MousseIcons.alert
            : (step == "Progress" || step == "Loaded skill") ? MousseIcons.info : MousseIcons.terminal
        let hasText = !row.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        VStack(alignment: .leading, spacing: 4) {
            Button(action: toggle) {
                HStack(spacing: 10) {
                    IconView(icon: icon, size: 16, color: step == "Warning" ? MousseColor.warning : MousseColor.textMuted.opacity(active ? 1 : 0.8))
                    Text(step).font(MousseType.callout).foregroundStyle(MousseColor.textMuted).lineLimit(1)
                    if hasText {
                        IconView(icon: MousseIcons.chevronRight, size: 13, color: MousseColor.textMuted.opacity(0.7))
                            .rotationEffect(.degrees(open ? 90 : 0))
                    }
                    Spacer(minLength: 0)
                }
                .frame(minHeight: 36)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(!hasText)
            .accessibilityHint(hasText ? (open ? "Hides details" : "Shows details") : "")
            if open && hasText {
                if step == "Thinking" {
                    Text(row.text).font(MousseType.callout).foregroundStyle(MousseColor.textMuted).textSelection(.enabled)
                        .padding(.leading, 26).padding(.bottom, 8)
                } else {
                    Text(row.text).font(MousseType.codeSmall).foregroundStyle(MousseColor.text).textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(10)
                        .background(MousseColor.sunken, in: RoundedRectangle(cornerRadius: MousseTokens.radiusCode, style: .continuous))
                        .padding(.leading, 26).padding(.bottom, 8)
                }
            }
        }
    }
}

private struct WorkingRow: View {
    var body: some View {
        HStack(spacing: 10) {
            WorkingDots()
            ShimmerText(text: "Working…", font: MousseType.callout, color: MousseColor.textSecondary)
        }
        .padding(.vertical, 10)
        .accessibilityElement(children: .combine)
    }
}

struct Pill: View {
    let text: String
    let icon: MousseIcon
    var raised = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                IconView(icon: icon, size: 15)
                Text(text).font(MousseType.subhead).foregroundStyle(MousseColor.text)
            }
            .padding(.horizontal, 14)
            .frame(minHeight: 40)
            .background(Group {
                if raised { LitSurface(shape: Capsule(), fill: MousseColor.elevated, kind: .pill) } else { Capsule().fill(MousseColor.pressed) }
            })
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
    }
}

private struct TranscriptSkeleton: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack { Spacer(); RoundedRectangle(cornerRadius: 16).fill(MousseColor.skeleton).frame(width: 210, height: 44) }
            ForEach(0..<3, id: \.self) { index in
                Capsule().fill(MousseColor.skeleton).frame(height: 14).padding(.trailing, index == 2 ? 140 : 20)
            }
            HStack { Spacer(); RoundedRectangle(cornerRadius: 16).fill(MousseColor.skeleton).frame(width: 150, height: 44) }
        }
        .padding(.vertical, 16)
        .accessibilityLabel("Loading conversation…")
    }
}

/// A message the person typed: not a notice from Mousse, nor one an agent or a bot sent.
private func ownMessage(_ row: MobileMessage) -> Bool { row.role == "user" && row.notice == nil && row.sender == nil }

/// A message the actions work on: the person's, an agent's or the reply, with words; not a notice or a turn's end.
private func actionable(_ row: MobileMessage) -> Bool {
    row.notice == nil && row.outcome == nil && row.step == nil && (row.role == "user" || row.role == "assistant") && !row.text.isEmpty
}

/// Whose message a reply answers, in the bar over the composer.
private func replyTitle(_ row: MobileMessage) -> String {
    if let sender = row.sender { return "Replying to \(sender.name)" }
    return row.role == "user" ? "Replying to your message" : "Replying to the agent"
}
