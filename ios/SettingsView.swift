import SwiftUI

/// Settings: Connections first (every paired computer, how it is reached, pair another), then About.
struct SettingsView: View {
    @ObservedObject var model: HomeModel
    let sessions: MobileSessions
    let pair: () -> Void
    /// A computer to open on top at once (demo routes).
    var then: [Above] = []
    @Environment(\.coreObjects) private var core
    @State private var above: Above?
    @State private var reach: [String: [MobileReach]] = [:]
    @State private var thenUntil = Date().addingTimeInterval(5)

    var body: some View {
        let computers = model.view.computers
        List {
            Section {
                ForEach(computers, id: \.id) { computer in
                    Button { above = .computer(computer.id) } label: {
                        HStack(spacing: MousseTokens.space3) {
                            IconTile(icon: MousseIcons.computer, color: computer.kind == .online ? MousseColor.accentText : MousseColor.textMuted)
                            VStack(alignment: .leading, spacing: 5) {
                                Text(computer.name).font(MousseType.rowTitle).foregroundStyle(MousseColor.text).lineLimit(2)
                                HStack(spacing: 8) {
                                    StatusChip(text: computer.kind.label, tone: computer.kind.tone).fixedSize()
                                    if let words = reachWords(reach[computer.id] ?? []) {
                                        Text(words).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary).lineLimit(1)
                                    }
                                }
                            }
                            Spacer(minLength: 0)
                            Chevron()
                        }
                        .padding(.vertical, 6)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .listRowBackground(MousseColor.raised)
                    .listRowSeparatorTint(MousseColor.line)
                }
            } header: {
                SectionLabel(text: "Connections")
            }
            Section {
                Button(action: pair) {
                    HStack(spacing: MousseTokens.space3) {
                        IconTile(icon: MousseIcons.plus)
                        Text("Pair another computer").font(MousseType.rowTitle).foregroundStyle(MousseColor.accentText)
                        Spacer(minLength: 0)
                    }
                    .padding(.vertical, 6)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .listRowBackground(MousseColor.raised)
            }
            Section {
                AboutRow(title: "Version", value: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "")
                AboutRow(title: "Connection protocol", value: engineProtocol())
            } header: {
                SectionLabel(text: "About")
            }
        }
        .listStyle(.insetGrouped)
        .mousseList()
        .navigationTitle("Settings")
        .navigationBarTitleDisplayMode(.inline)
        .mousseDetailBar()
        .modifier(PushLink(route: $above) { shown in
            if case let .computer(id) = shown { ComputerView(model: model, sessions: sessions, id: id) }
        })
        .onAppear { readReach(computers) }
        .task {
            // The navigation view undoes a second push made while the first still settles at launch, so the computer
            // opens once this screen has settled, and again if it was undone.
            guard let next = then.first else { return }
            for _ in 0..<2 {
                try? await Task.sleep(nanoseconds: 1_200_000_000)
                guard !Task.isCancelled, above == nil, Date() < thenUntil else { return }
                above = next
            }
        }
        .onChange(of: computers.map(\.id)) { _ in readReach(model.view.computers) }
    }
}

extension SettingsView {
    private func readReach(_ computers: [MobileHomeComputer]) {
        reach = Dictionary(uniqueKeysWithValues: computers.map { ($0.id, core.reach(sessions, computer: $0.id)) })
    }
}

private struct AboutRow: View {
    let title: String
    let value: String

    var body: some View {
        HStack {
            Text(title).font(MousseType.rowTitle).foregroundStyle(MousseColor.text)
            Spacer(minLength: MousseTokens.space3)
            Text(value).font(MousseType.callout).foregroundStyle(MousseColor.textSecondary).lineLimit(1)
        }
        .frame(minHeight: 44)
        .accessibilityElement(children: .combine)
        .listRowBackground(MousseColor.raised)
        .listRowSeparatorTint(MousseColor.line)
    }
}

/// How a computer is reached, in a few words: the route that connected last first.
func reachWords(_ reach: [MobileReach]) -> String? {
    var kinds: [String] = []
    for route in reach.enumerated().sorted(by: { ($0.element.last ? 0 : 1, $0.offset) < ($1.element.last ? 0 : 1, $1.offset) }) {
        let word: String
        switch route.element.kind {
        case "network": word = "Same network"
        case "tunnel": word = "Tunnel"
        case "relay": word = "Relay"
        default: word = route.element.kind
        }
        if !kinds.contains(word) { kinds.append(word) }
    }
    return kinds.isEmpty ? nil : kinds.joined(separator: " · ")
}

/// One computer: its state, how this phone reaches it, what the home shows of it, and Forget.
struct ComputerView: View {
    @ObservedObject var model: HomeModel
    let sessions: MobileSessions
    let id: String
    @Environment(\.coreObjects) private var core
    @Environment(\.dismiss) private var dismiss
    @State private var reach: [MobileReach] = []

    var body: some View {
        if let computer = model.view.computers.first(where: { $0.id == id }) {
            EveryNow { now in
                List {
                    Section {
                        if reach.isEmpty {
                            Text("No saved route.").font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
                                .listRowBackground(MousseColor.raised)
                        }
                        ForEach(Array(reach.enumerated()), id: \.offset) { _, route in
                            HStack(spacing: MousseTokens.space3) {
                                IconTile(icon: route.kind == "network" ? MousseIcons.computer : MousseIcons.link)
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(reachWords([route]) ?? "").font(MousseType.rowTitle).foregroundStyle(MousseColor.text)
                                    Text(route.host).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary).lineLimit(1)
                                }
                                Spacer(minLength: 0)
                                if route.last {
                                    Text("Last used").font(MousseType.caption).foregroundStyle(MousseColor.textMuted)
                                }
                            }
                            .padding(.vertical, 6)
                            .accessibilityElement(children: .combine)
                            .listRowBackground(MousseColor.raised)
                            .listRowSeparatorTint(MousseColor.line)
                        }
                    } header: {
                        SectionLabel(text: "Reached by")
                    }
                    Section {
                        HStack {
                            Text("Threads").font(MousseType.rowTitle).foregroundStyle(MousseColor.text)
                            Spacer()
                            Text(String(computer.threads)).font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
                        }
                        .frame(minHeight: 44)
                        .accessibilityElement(children: .combine)
                        .listRowBackground(MousseColor.raised)
                        .listRowSeparatorTint(MousseColor.line)
                        if let at = computer.savedAt {
                            VStack(alignment: .leading, spacing: 3) {
                                Text("Showing a saved copy").font(MousseType.rowTitle).foregroundStyle(MousseColor.text)
                                Text("Saved \(agoWords(at, now: now))").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                            }
                            .padding(.vertical, 6)
                            .accessibilityElement(children: .combine)
                            .listRowBackground(MousseColor.raised)
                        }
                    } header: {
                        SectionLabel(text: "On the home")
                    }
                    Section {
                        ConnectionAndSpeed(sessions: sessions, computer: computer.status)
                            .listRowInsets(EdgeInsets())
                            .listRowBackground(Color.clear)
                            .listRowSeparator(.hidden)
                        ForgetComputerButton(sessions: sessions, computer: computer.status) { dismiss() }
                            .listRowInsets(EdgeInsets())
                            .listRowBackground(Color.clear)
                            .listRowSeparator(.hidden)
                    }
                    .padding(.top, MousseTokens.space4)
                }
                .listStyle(.insetGrouped)
                .mousseList()
            }
            .navigationTitle(computer.name)
            .navigationBarTitleDisplayMode(.inline)
            .mousseDetailBar()
            .toolbar {
                ToolbarItem(placement: .principal) {
                    VStack(spacing: 1) {
                        Text(computer.name).font(MousseType.headline).foregroundStyle(MousseColor.text).lineLimit(1)
                        Text(computer.kind.label).font(MousseType.caption).foregroundStyle(computer.kind.tone.color).lineLimit(1)
                    }
                    .accessibilityElement(children: .combine)
                    .accessibilityAddTraits(.isHeader)
                }
            }
            .onAppear { reach = core.reach(sessions, computer: id) }
        } else {
            // Forgotten: nothing left to show.
            MousseColor.canvas.ignoresSafeArea().onAppear { dismiss() }
        }
    }
}
