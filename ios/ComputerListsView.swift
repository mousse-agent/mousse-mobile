import SwiftUI

struct ComputerListsView: View {
    let sessions: MobileSessions
    let pairing: MobilePairing
    @State private var computers: [ComputerStatus] = []
    @State private var showingPairing = false
    @State private var invitation: URL?

    var body: some View {
        NavigationView {
            List {
                if computers.isEmpty {
                    StateView(icon: MousseIcons.computer, title: "No paired computers",
                              message: "Pair this phone with Mousse on your computer to open its threads here.",
                              action: "Pair a computer") { pair() }
                        .plainRow()
                }
                Section {
                    ForEach(computers, id: \.identity) { computer in
                        NavigationLink(destination: ComputerThreadsView(sessions: sessions, computer: computer)) {
                            HStack(spacing: 12) {
                                IconTile(icon: MousseIcons.computer)
                                VStack(alignment: .leading, spacing: 5) {
                                    Text(computer.name).font(MousseType.rowTitle).foregroundStyle(MousseColor.text)
                                    StatusChip(text: computer.kind.label, tone: computer.kind.tone)
                                }
                            }
                            .padding(.vertical, 6)
                        }
                        .listRowBackground(MousseColor.raised)
                        .listRowSeparatorTint(MousseColor.line)
                    }
                }
            }
            .listStyle(.insetGrouped)
            .mousseList()
            .navigationTitle("Computers")
            .toolbar {
                ToolbarItem(placement: .navigationBarTrailing) {
                    IconButton(icon: MousseIcons.plus, label: "Pair a computer", color: MousseColor.accentText) { pair() }
                }
            }
        }
        .navigationViewStyle(.stack)
        .task {
            var current = sessions.statuses()
            while !Task.isCancelled {
                computers = current.computers
                current = await sessions.nextStatuses(afterRevision: current.revision)
            }
        }
        .onOpenURL { url in
            guard url.scheme?.lowercased() == "mousse", url.host?.lowercased() == "pair" else { return }
            invitation = url
            showingPairing = true
        }
        .sheet(isPresented: $showingPairing) {
            NavigationView {
                PairingView(engine: pairing, invitationURL: invitation)
                    .toolbar {
                        ToolbarItem(placement: .navigationBarLeading) {
                            IconButton(icon: MousseIcons.close, label: "Done", color: MousseColor.text) { showingPairing = false }
                        }
                    }
                    .navigationBarTitleDisplayMode(.inline)
            }
            .navigationViewStyle(.stack)
        }
    }

    private func pair() {
        invitation = nil
        showingPairing = true
    }
}

struct ComputerThreadsView: View {
    let sessions: MobileSessions
    let computer: ComputerStatus
    @Environment(\.coreObjects) private var core
    @State private var state: MobileThreadList?
    @State private var fault: String?
    @State private var watcher: MobileLists?
    @State private var attempt = 0
    @State private var creatingThread = false
    @State private var newThread: MobileThreadRow?
    @State private var showCreatedThread = false
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        List {
            Section {
                NavigationLink(destination: BotsView(sessions: sessions, computer: computer.identity, computerName: computer.name)) {
                    HStack(spacing: 12) {
                        IconTile(icon: MousseIcons.mouse)
                        VStack(alignment: .leading, spacing: 3) {
                            Text("Bots").font(MousseType.rowTitle).foregroundStyle(MousseColor.text)
                            Text("Chat with this computer’s bots").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                        }
                    }
                    .padding(.vertical, 6)
                }
                .listRowBackground(MousseColor.raised)
            }
            Section {
                if let fault {
                    StateView(icon: MousseIcons.alert, title: fault, tone: .danger, action: "Try again") { attempt += 1 }.plainRow()
                } else if let state {
                    if let failure = state.failure {
                        StateView(icon: failure.icon, title: failure.label,
                                  message: state.reason == failure.label ? nil : state.reason, tone: failure.tone,
                                  action: "Try again") { attempt += 1 }
                            .plainRow()
                    } else if !state.loaded {
                        SkeletonRows(count: 6, leading: false).plainRow()
                    } else if state.threads.isEmpty {
                        StateView(icon: MousseIcons.chat, title: "No threads", message: "Threads started on this computer show up here.",
                                  action: "New thread", perform: startThread).plainRow()
                    }
                    if state.failure == nil {
                        ForEach(state.threads, id: \.id) { thread in
                            NavigationLink(destination: ThreadView(sessions: sessions, computer: computer.identity, computerName: computer.name, thread: thread)) {
                                ThreadRowView(thread: thread)
                            }
                            .listRowBackground(MousseColor.raised)
                            .listRowSeparatorTint(MousseColor.line)
                        }
                    }
                } else {
                    SkeletonRows(count: 6, leading: false).plainRow()
                }
            } header: {
                SectionLabel(text: "Threads")
            }
            Section {
                ForgetComputerButton(sessions: sessions, computer: computer) { dismiss() }
                    .listRowInsets(EdgeInsets())
                    .listRowBackground(Color.clear)
                    .listRowSeparator(.hidden)
            }
            .padding(.top, MousseTokens.space4)
        }
        .listStyle(.insetGrouped)
        .mousseList()
        .refreshable {
            attempt += 1
            for _ in 0..<40 {
                try? await Task.sleep(nanoseconds: 100_000_000)
                if state?.loaded == true || state?.failure != nil || fault != nil { break }
            }
        }
        .navigationTitle(computer.name)
        .toolbar {
            ToolbarItem(placement: .navigationBarTrailing) {
                HStack(spacing: 0) {
                    StatusChip(text: computer.kind.label, tone: computer.kind.tone).fixedSize()
                    IconButton(icon: MousseIcons.plus, label: "New thread", color: MousseColor.accentText, action: startThread)
                }
            }
        }
        .sheet(isPresented: $creatingThread, onDismiss: openCreatedThread) {
            NewThreadSheet(start: core.threadStart(sessions, computer: computer.identity),
                           computerName: computer.name) { thread in
                newThread = thread
                creatingThread = false
            }
        }
        .background {
            NavigationLink(isActive: $showCreatedThread) {
                if let newThread {
                    ThreadView(sessions: sessions, computer: computer.identity, computerName: computer.name, thread: newThread)
                }
            } label: { EmptyView() }
        }
        .task(id: "\(computer.identity)/\(attempt)") {
            fault = nil
            if attempt > 0 { state = nil }
            do {
                let lists = try core.lists(sessions, computer: computer.identity)
                watcher = lists
                defer { lists.stop() }
                var next = lists.current()
                while !Task.isCancelled {
                    state = next
                    next = await lists.next(after: next.revision)
                }
            } catch {
                fault = "Couldn’t load threads."
            }
        }
        .onDisappear {
            watcher?.stop()
            watcher = nil
        }
    }

    private func startThread() {
        newThread = nil
        creatingThread = true
    }

    private func openCreatedThread() {
        if newThread != nil { showCreatedThread = true }
    }
}

/// Desktop's thread card: project and status on the first line, the title below.
private struct ThreadRowView: View {
    let thread: MobileThreadRow

    var body: some View {
        let status = ThreadStatus(activity: thread.activity)
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 5) {
                IconView(icon: MousseIcons.folder, size: 13, color: MousseColor.textMuted)
                Text(thread.project ?? "No project").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary).lineLimit(1)
                Spacer(minLength: 8)
                if let status {
                    StatusMark(status: status)
                    Text(status.label).font(MousseType.footnote).foregroundStyle(status.tone.color).lineLimit(1)
                }
                if let age = relativeAge(thread.updatedAt) {
                    Text(status == nil ? age : "· \(age)").font(MousseType.footnote).foregroundStyle(MousseColor.textMuted).lineLimit(1)
                }
            }
            Text(thread.title).font(MousseType.rowTitle).foregroundStyle(MousseColor.text).lineLimit(2)
        }
        .padding(.vertical, 5)
        .accessibilityElement(children: .combine)
    }
}

struct ThreadStatus {
    let label: String
    let tone: Tone
    let icon: MousseIcon?

    /// The core's activity words, shown with desktop's status marks.
    init?(activity: String?) {
        switch activity {
        case "Working": (label, tone, icon) = ("Working", .running, nil)
        case "Input": (label, tone, icon) = ("Needs you", .needsYou, MousseIcons.question)
        case "Waiting": (label, tone, icon) = ("Waiting", .neutral, MousseIcons.info)
        case "Paused": (label, tone, icon) = ("Paused", .warning, MousseIcons.info)
        case "Done": (label, tone, icon) = ("Done", .success, MousseIcons.check)
        case "Failed": (label, tone, icon) = ("Failed", .danger, MousseIcons.alert)
        case let other?: (label, tone, icon) = (other, .neutral, nil)
        case nil: return nil
        }
    }
}

struct StatusMark: View {
    let status: ThreadStatus
    var body: some View {
        if let icon = status.icon {
            IconView(icon: icon, size: 13, color: status.tone.color, weight: 2.2)
        } else {
            Spinner(size: 12, color: status.tone.color)
        }
    }
}

private let isoFormatter: ISO8601DateFormatter = {
    let formatter = ISO8601DateFormatter()
    formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    return formatter
}()
private let isoPlain = ISO8601DateFormatter()

/// "now", "5m", "3h", "2d", or a short date, like desktop's thread ages.
func relativeAge(_ iso: String?, now: Date = Date()) -> String? {
    guard let iso, let date = isoFormatter.date(from: iso) ?? isoPlain.date(from: iso) else { return nil }
    let minutes = Int(now.timeIntervalSince(date) / 60)
    switch minutes {
    case ..<1: return "now"
    case ..<60: return "\(minutes)m"
    case ..<(24 * 60): return "\(minutes / 60)h"
    case ..<(7 * 24 * 60): return "\(minutes / (24 * 60))d"
    default: return date.formatted(.dateTime.day().month(.abbreviated))
    }
}

extension ComputerStatusKind {
    var label: String {
        switch self {
        case .online: return "Connected"
        case .connecting: return "Connecting"
        case .offline: return "Offline"
        // Refused at the connection: the computer removed this phone's pairing.
        case .accessDenied: return "No longer accepts this phone"
        case .updateNeeded: return "Update needed"
        }
    }

    var tone: Tone {
        switch self {
        case .online: return .success
        case .connecting: return .warning
        case .offline: return .neutral
        case .accessDenied, .updateNeeded: return .danger
        }
    }
}

extension CallFailureKind {
    var label: String {
        switch self {
        case .connecting: return "Connecting"
        case .offline: return "Offline"
        case .busy: return "Busy"
        case .didNotAnswer: return "Didn’t answer"
        case .accessDenied: return "Access denied"
        case .updateNeeded: return "Update needed"
        case .mayHaveHappened: return "May have happened"
        }
    }

    var tone: Tone {
        switch self {
        case .connecting, .busy: return .warning
        case .offline, .didNotAnswer: return .neutral
        default: return .danger
        }
    }

    var icon: MousseIcon {
        switch self {
        case .accessDenied: return MousseIcons.lock
        case .updateNeeded: return MousseIcons.refresh
        case .offline, .didNotAnswer, .connecting: return MousseIcons.offline
        default: return MousseIcons.alert
        }
    }
}
