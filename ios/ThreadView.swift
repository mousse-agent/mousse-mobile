import SwiftUI

struct ThreadView: View {
    let sessions: MobileSessions
    let computer: String
    let thread: MobileThreadRow
    var computerName = ""
    @State private var state: MobileConversation?
    @State private var watcher: MobileThread?
    @State private var failed = false
    @State private var positioned = false
    @State private var composer: MobileComposer?
    @State private var composing = false
    @State private var outbox: MobileOutbox?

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
    @State private var media: MobileThreadMedia?
    @State private var expanded: String?
    @State private var fullText: String?
    @State private var fullTextMissing = false

    @State private var showingFiles = false

    private var workspace: MobileWorkspace {
        MobileWorkspace(sessions: sessions, computer: computer, thread: thread.id)
    }

    var body: some View {
        ScrollViewReader { scroll in
            List {
                if !computerName.isEmpty { Text(computerName).font(.caption).foregroundStyle(.secondary) }
                if let state {
                    if let failure = state.failure {
                        Text(state.reason ?? failure.label).foregroundStyle(.secondary)
                    }
                    if state.working { ProgressView("Working…") }
                    if !state.loaded && state.failure == nil { ProgressView("Loading conversation…") }
                    if state.loaded && state.messages.isEmpty && outgoing.isEmpty && !state.hasEarlier {
                        Text("No messages").foregroundStyle(.secondary)
                    }
                    if state.hasEarlier {
                        Color.clear.frame(height: 1)
                            .onAppear {
                                if positioned && !state.viewingHistory && state.messages.count > 10 { watcher?.earlier() }
                            }
                            .accessibilityHidden(true)
                    }
                    let held = Set(heldHostRows(rows: state.messages.map(\.sendKeys), outgoing: outgoing).map(Int.init))
                    ForEach(Array(state.messages.enumerated()).filter { !held.contains($0.offset) }, id: \.offset) { index, message in
                        messageRow(message, index: index, rows: state.messages)
                            .listRowBackground(MousseTokens.canvas)
                            .listRowSeparator(.hidden)
                            .id(message.id + String(index))
                            .onAppear {
                                if !message.sendKeys.isEmpty { sendTrace("host row appeared") }
                            }
                    }
                    ForEach(outgoing, id: \.id) { OutgoingMessage(row: $0) }
                    if let watcher { ThreadControls(controls: watcher.controls(), state: state) }
                    Color.clear.frame(height: 1).id("latest-message")
                } else if failed {
                    Text("Couldn’t open this thread.")
                } else {
                    ProgressView("Loading conversation…")
                }
            }
            .mousseList()
            .mousseKeyboardAnchor(enabled: composing && state?.viewingHistory != true) {
                scroll.scrollTo("latest-message", anchor: .bottom)
            }
            .onChange(of: outgoing.last?.id) { id in
                if id != nil {
                    if state?.viewingHistory == true { watcher?.latest() }
                    scroll.scrollTo("latest-message", anchor: .bottom)
                }
            }
            .onChange(of: state?.loaded) { loaded in
                if loaded == true {
                    scroll.scrollTo("latest-message", anchor: .bottom)
                    positioned = true
                }
            }
            .onChange(of: state?.viewingHistory) { history in
                if history == false { scroll.scrollTo("latest-message", anchor: .bottom) }
            }
        }
        .onChange(of: confirmed) { _ in confirmOutgoing() }
        .onChange(of: outbox?.revision) { _ in confirmOutgoing() }
        .task(id: composer.map(ObjectIdentifier.init)) {
            if let composer {
                await watchOutbox(composer) { outbox = $0 }
            }
        }
        .safeAreaInset(edge: .bottom) {
            if let composer, state?.loaded == true {
                ThreadComposer(
                    composer: composer,
                    working: state?.working == true,
                    controls: watcher?.controls(),
                    runId: state?.runId,
                    onFocusChange: { composing = $0 },
                    settings: state,
                    computer: computer
                )
            }
        }
        .background {
            NavigationLink(isActive: $showingFiles) {
                WorkspaceFilesView(workspace: workspace)
            } label: { EmptyView() }
        }
        .navigationTitle(thread.title)
        .toolbar {
            ToolbarItem(placement: .navigationBarTrailing) {
                Menu {
                    Button("Files") { showingFiles = true }
                } label: {
                    Label("Workspace", systemImage: "ellipsis.circle")
                }
            }
            ToolbarItemGroup(placement: .bottomBar) {
                if state?.hasEarlier == true {
                    Button("Load earlier messages") { watcher?.earlier() }
                }
                if state?.viewingHistory == true {
                    Spacer()
                    Button("Back to latest") { watcher?.latest() }
                }
            }
        }
        .task(id: thread.id) {
            composer = MobileComposer(sessions: sessions, computer: computer, thread: thread.id)
            media = MobileThreadMedia(sessions: sessions, computer: computer, thread: thread.id)
            do {
                let reader = try MobileThread(sessions: sessions, computer: computer, thread: thread.id)
                watcher = reader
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

    private func messageRow(_ row: MobileMessage, index: Int, rows: [MobileMessage]) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(row.step ?? (row.role == "user" ? "You" : row.role == "assistant" ? "Mousse" : "System"))
                .font(.caption.weight(.semibold)).foregroundStyle(.secondary)
            ForEach(Array((expanded == row.id ? fullText ?? row.text : row.text).components(separatedBy: "```").enumerated()), id: \.offset) { index, block in
                if !block.isEmpty {
                    if index.isMultiple(of: 2) {
                        let rendered = try? AttributedString(markdown: block, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace))
                        Text(rendered ?? AttributedString(block)).textSelection(.enabled)
                    } else {
                        let code = block.firstIndex(of: "\n").map { String(block[block.index(after: $0)...]) } ?? block
                        ScrollView(.horizontal) {
                            Text(code).font(.system(.body, design: .monospaced)).textSelection(.enabled)
                        }
                        CopyButton("Copy code", text: code.hasSuffix("\n") ? String(code.dropLast()) : code)
                    }
                }
            }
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
                if expanded == row.id && fullText == nil {
                    if fullTextMissing { Text("Couldn’t load the full message.").font(.caption) }
                    else { ProgressView() }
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
                ForEach(Array(row.media.enumerated()), id: \.offset) { _, item in
                    ThreadPicture(media: media, owner: computer, thread: thread.id, message: row.id, item: item)
                }
            }
            if (row.step == nil || row.outcome != nil) && !row.text.isEmpty {
                CopyButton {
                    // A shortened row copies the whole message, never the phone's excerpt.
                    guard row.shortened else { return row.text }
                    return await media?.fullText(message: row.id,
                        previous: index > 0 ? rows[index - 1].id : nil,
                        next: index + 1 < rows.count ? rows[index + 1].id : nil)
                }
            }
        }
        .padding(MousseTokens.gap)
        .background(row.role == "user" ? MousseTokens.bubble : Color.clear,
                    in: RoundedRectangle(cornerRadius: MousseTokens.bubbleRadius))
        .padding(.vertical, 3)
    }
}
