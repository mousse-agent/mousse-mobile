import SwiftUI

struct ThreadView: View {
    let sessions: MobileSessions
    let computer: String
    let thread: MobileThreadRow
    @State private var state: MobileConversation?
    @State private var watcher: MobileThread?
    @State private var failed = false
    @State private var positioned = false

    var body: some View {
        ScrollViewReader { scroll in
            List {
                if let state {
                    if let failure = state.failure {
                        Text(state.reason ?? failure.label).foregroundStyle(.secondary)
                    }
                    if state.working { ProgressView("Working…") }
                    if !state.loaded && state.failure == nil { ProgressView("Loading conversation…") }
                    if state.loaded && state.messages.isEmpty && !state.hasEarlier {
                        Text("No messages").foregroundStyle(.secondary)
                    }
                    if state.hasEarlier {
                        Color.clear.frame(height: 1)
                            .onAppear {
                                if positioned && !state.viewingHistory && state.messages.count > 10 { watcher?.earlier() }
                            }
                            .accessibilityHidden(true)
                    }
                    ForEach(Array(state.messages.enumerated()), id: \.offset) { _, message in
                        messageRow(message)
                    }
                    Color.clear.frame(height: 1).id("latest-message")
                } else if failed {
                    Text("Couldn’t open this thread.")
                } else {
                    ProgressView("Loading conversation…")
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
        .navigationTitle(thread.title)
        .toolbar {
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

    private func messageRow(_ row: MobileMessage) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(row.step ?? (row.role == "user" ? "You" : row.role == "assistant" ? "Mousse" : "System"))
                .font(.caption.weight(.semibold)).foregroundStyle(.secondary)
            ForEach(Array(row.text.components(separatedBy: "```").enumerated()), id: \.offset) { index, block in
                if !block.isEmpty {
                    if index.isMultiple(of: 2) {
                        let rendered = try? AttributedString(markdown: block, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace))
                        Text(rendered ?? AttributedString(block)).textSelection(.enabled)
                    } else {
                        let code = block.firstIndex(of: "\n").map { String(block[block.index(after: $0)...]) } ?? block
                        ScrollView(.horizontal) {
                            Text(code).font(.system(.body, design: .monospaced)).textSelection(.enabled)
                        }
                    }
                }
            }
            if row.attachments {
                Label("Attachments can’t be opened on this version of the phone app.", systemImage: "paperclip")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
        .padding(.vertical, 3)
    }
}
