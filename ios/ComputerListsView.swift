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
                    Text("No paired computers")
                        .foregroundStyle(.secondary)
                }
                ForEach(computers, id: \.identity) { computer in
                    NavigationLink(destination: ComputerThreadsView(sessions: sessions, computer: computer)) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(computer.name).font(.headline)
                            Text(computer.kind.label)
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                    }
                }
            }
            .mousseList()
            .navigationTitle("Computers")
            .toolbar {
                Button("Pair a computer") {
                    invitation = nil
                    showingPairing = true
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
                    .toolbar { Button("Done") { showingPairing = false } }
            }
            .navigationViewStyle(.stack)
        }
    }
}

struct ComputerThreadsView: View {
    let sessions: MobileSessions
    let computer: ComputerStatus
    @Environment(\.coreObjects) private var core
    @State private var state: MobileThreadList?
    @State private var fault: String?
    @State private var watcher: MobileLists?
    @State private var creatingThread = false
    @State private var newThread: MobileThreadRow?
    @State private var showCreatedThread = false
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        List {
            Section {
                Button("New thread") { newThread = nil; creatingThread = true }
                NavigationLink("Bots", destination: BotsView(sessions: sessions, computer: computer.identity))
            }
            if let fault { Text(fault).foregroundStyle(.secondary) }
            if let state {
                if let failure = state.failure {
                    Text(state.reason ?? failure.label)
                        .foregroundStyle(.secondary)
                } else if !state.loaded {
                    ProgressView("Loading threads…")
                } else if state.threads.isEmpty {
                    Text("No threads").foregroundStyle(.secondary)
                }
                ForEach(state.threads, id: \.id) { thread in
                    NavigationLink(destination: ThreadView(sessions: sessions, computer: computer.identity, thread: thread, computerName: computer.name)) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(thread.title).font(.headline)
                            Text(thread.project ?? "No project")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                            if state.failure == nil, let activity = thread.activity {
                                Text(activity).font(.caption).foregroundStyle(.secondary)
                            }
                        }
                    }
                }
            }
            Section { ForgetComputerButton(sessions: sessions, computer: computer) { dismiss() } }
        }
        .mousseList()
        .navigationTitle(computer.name)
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
                    ThreadView(sessions: sessions, computer: computer.identity, thread: newThread, computerName: computer.name)
                }
            } label: { EmptyView() }
        }
        .task(id: computer.identity) {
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
    private func openCreatedThread() {
        if newThread != nil { showCreatedThread = true }
    }
}

private extension ComputerStatusKind {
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
}
