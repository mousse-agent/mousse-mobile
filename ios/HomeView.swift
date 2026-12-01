import SwiftUI
import UIKit

/// Where the home opens. The app opens on Threads; demo mode can start anywhere (docs/agent-ui-loop.md).
struct HomeStart {
    var tab = HomeTabKey.threads
    var filter = HomeFilter.all
    var stack: [Above] = []
    var newThread = false
    var newProject: String? = nil
    var selecting = 0
}

enum HomeTabKey {
    static let threads = "threads"
    static let bots = "bots"
    static let usage = "usage"
}

enum HomeFilter {
    static let all = "all"
    static let unread = "unread"
    static let needs = "needs"
    static let working = "working"
}

/// One screen above the home.
enum Above: Hashable {
    case thread(computer: String, id: String, title: String)
    case bot(computer: String, id: String, name: String)
    case settings
    case computer(String)
    case archived
}

extension MobileHomeComputer {
    var status: ComputerStatus { ComputerStatus(identity: id, name: name, kind: kind) }
}

/// The merged home as the core tells it, watched for the life of the home.
@MainActor
final class HomeModel: ObservableObject {
    let home: MobileHome
    @Published private(set) var view: MobileHomeView

    init(home: MobileHome) {
        self.home = home
        view = home.current()
    }

    func watch() async {
        var current = view
        markShown(current)
        while !Task.isCancelled {
            let next = await home.next(after: current.revision)
            // A stopped home answers at once with what it had: stop watching.
            guard !Task.isCancelled, next.revision > current.revision else { return }
            current = next
            view = next
            markShown(next)
        }
    }

    /// How long a cold start takes to show the home's threads (SpeedLog.swift).
    private func markShown(_ view: MobileHomeView) {
        if !view.threads.isEmpty || !view.loading { Speed.coldStartMark("threads shown", last: true) }
    }

    /// Several computers: then a row says which one it is on.
    var several: Bool { view.computers.filter { $0.kind != .accessDenied }.count > 1 }

    /// Desktop clears its unread "Done" when the thread is shown.
    func opened(_ row: MobileHomeThread) {
        guard row.unread else { return }
        let home = home
        Task { _ = await home.markSeen(computer: row.computer, thread: row.id) }
    }
}

/**
 * The one home: every paired computer's threads and bots together, newest first, with a computer only as a quiet label.
 * Threads, Bots and Usage are tabs; Settings (connections first) is at the top right.
 */
struct HomeView: View {
    let sessions: MobileSessions
    let pair: () -> Void
    var start = HomeStart()
    /// Opens pairing with a pairing link tapped in a message.
    var pairLink: (URL) -> Void = { _ in }
    @Environment(\.coreObjects) private var core
    @State private var model: HomeModel?
    @State private var opener: LinkOpener?
    @State private var failed = false

    var body: some View {
        NavigationView {
            Group {
                if let model {
                    HomeScreen(model: model, sessions: sessions, pair: pair, start: start)
                } else if failed {
                    StateView(icon: MousseIcons.alert, title: "Couldn’t open the home.", tone: .danger)
                        .navigationBarHidden(true)
                } else {
                    MousseColor.canvas.ignoresSafeArea().navigationBarHidden(true)
                }
            }
        }
        .navigationViewStyle(.stack)
        // Links in any text, and links from outside the app, open over the screen they came from (MessageLinks.swift).
        .environment(\.linkOpener, opener)
        .onAppear {
            Speed.coldStartMark("home shown")
            guard model == nil, !failed else { return }
            do {
                let model = HomeModel(home: try core.home(sessions))
                self.model = model
                opener = LinkOpener(links: core.links(sessions), model: model, sessions: sessions, pair: pair, pairWith: pairLink)
            } catch { failed = true }
        }
        // On the navigation view, not its root: pushing a thread doesn't stop the watch.
        .task(id: model.map(ObjectIdentifier.init)) { await model?.watch() }
        .onDisappear {
            model?.home.stop()
            model = nil
            opener = nil
        }
    }
}

/// Pushes one screen above this one (iOS 15's navigation view has no path). The last screen stays drawn while it
/// slides away.
struct PushLink<Destination: View>: ViewModifier {
    @Binding var route: Above?
    @ViewBuilder let destination: (Above) -> Destination
    @State private var shown: Above?

    func body(content: Content) -> some View {
        content
            .background(
                NavigationLink(isActive: Binding(get: { route != nil }, set: { if !$0 { route = nil } })) {
                    if let above = route ?? shown { destination(above) }
                } label: { EmptyView() }
                .hidden()
            )
            .onChange(of: route) { if let route = $0 { shown = route } }
    }
}

/// A screen above the home, live on the home's view.
struct AboveView: View {
    let above: Above
    @ObservedObject var model: HomeModel
    let sessions: MobileSessions
    let pair: () -> Void
    /// Screens to open on top of this one at once (demo routes).
    var then: [Above] = []

    var body: some View {
        let view = model.view
        switch above {
        case let .thread(computer, id, title):
            HomeThreadView(computer: computer, id: id, title: title, model: model, sessions: sessions, pair: pair)
                .id(above)
        case let .bot(computer, id, name):
            BotsView(sessions: sessions, computer: computer,
                     computerName: view.computers.first { $0.id == computer }?.name ?? "",
                     bot: view.bots.first { $0.computer == computer && $0.bot.id == id }?.bot ?? placeholderBot(id: id, name: name))
        case .settings:
            SettingsView(model: model, sessions: sessions, pair: pair, then: then)
        case let .computer(id):
            ComputerView(model: model, sessions: sessions, id: id)
        case .archived:
            ArchivedView(model: model, sessions: sessions, pair: pair)
        }
    }

    private func placeholderBot(id: String, name: String) -> MobileBotRow {
        MobileBotRow(id: id, name: name, colour: 0x9150FF, appearance: "", faceLayers: [], description: nil, status: nil,
                     state: nil, lastOutcome: nil, faceDrawn: false)
    }
}

/**
 * A thread above the home. A thread link in it opens that thread over it (ThreadView hosts its links). Its composer's
 * new-thread command starts a thread in the same project, at once when one connected computer has it and asking where
 * when two or more do; the new thread opens over this one, and Back comes back.
 */
private struct HomeThreadView: View {
    let computer: String
    let id: String
    let title: String
    @ObservedObject var model: HomeModel
    let sessions: MobileSessions
    let pair: () -> Void
    @State private var asking: NewThreadAsk?
    @State private var above: Above?

    var body: some View {
        let view = model.view
        let row = listed(in: view)
        ThreadView(sessions: sessions, computer: computer,
                   computerName: view.computers.first { $0.id == computer }?.name ?? "",
                   thread: MobileThreadRow(id: id, title: row?.title ?? title, project: row?.project, activity: row?.activity,
                                           updatedAt: nil),
                   newThread: { asking = NewThreadAsk(project: listed(in: model.view)?.projectKey) })
            .newThreadSheet($asking, model: model) { above = $0 }
            .modifier(PushLink(route: $above) { AboveView(above: $0, model: model, sessions: sessions, pair: pair) })
    }

    private func listed(in view: MobileHomeView) -> MobileHomeThread? {
        (view.threads + view.archived).first { $0.computer == computer && $0.id == id }
    }
}

/// Asked to start a thread, in a project when one is known (`MobileHomeProject.key`).
struct NewThreadAsk: Identifiable {
    let id = UUID()
    var project: String? = nil
}

/// The new-thread flow as a sheet; the thread it started opens once the sheet has gone.
private struct NewThreadSheet: ViewModifier {
    @Binding var asking: NewThreadAsk?
    let model: HomeModel
    let open: (Above) -> Void
    @State private var created: Above?

    func body(content: Content) -> some View {
        // The sheet carries its project: one built from isPresented keeps what it had when the body last ran.
        content.sheet(item: $asking, onDismiss: {
            guard let created else { return }
            self.created = nil
            open(created)
        }) { ask in
            NewThreadFlow(model: model, startProject: ask.project, dismiss: { asking = nil }) { computer, thread in
                created = .thread(computer: computer, id: thread.id, title: thread.title)
                asking = nil
            }
        }
    }
}

extension View {
    fileprivate func newThreadSheet(_ asking: Binding<NewThreadAsk?>, model: HomeModel,
                                    open: @escaping (Above) -> Void) -> some View {
        modifier(NewThreadSheet(asking: asking, model: model, open: open))
    }
}

private struct HomeScreen: View {
    @ObservedObject var model: HomeModel
    let sessions: MobileSessions
    let pair: () -> Void
    let start: HomeStart
    @State private var tab: String
    @State private var above: Above?
    @State private var asking: NewThreadAsk?
    @State private var query = ""
    @State private var filter: String
    @State private var selected: [String]
    @State private var notice: LinkNotice?
    @Environment(\.linkOpener) private var opener

    init(model: HomeModel, sessions: MobileSessions, pair: @escaping () -> Void, start: HomeStart) {
        self.model = model
        self.sessions = sessions
        self.pair = pair
        self.start = start
        _tab = State(initialValue: start.tab)
        _above = State(initialValue: start.stack.first)
        _asking = State(initialValue: start.newThread ? NewThreadAsk(project: start.newProject) : nil)
        _filter = State(initialValue: start.filter)
        _selected = State(initialValue: model.view.threads.prefix(start.selecting).map(\.key))
    }

    var body: some View {
        let view = model.view
        let unreadThreads = view.threads.filter { $0.available && ($0.unread || $0.activity == "Input") }.count
        let unreadBots = view.bots.reduce(0) { $0 + Int($1.bot.unread) }
        VStack(spacing: 0) {
            if !selected.isEmpty && tab == HomeTabKey.threads {
                SelectionActions(model: model, selected: $selected)
            } else {
                HomeTitleBar(title: "Mousse") {
                    IconButton(icon: MousseIcons.settings, label: "Settings", color: MousseColor.text) { above = .settings }
                }
            }
            Group {
                switch tab {
                case HomeTabKey.bots:
                    BotsTab(model: model, query: $query) { above = .bot(computer: $0.computer, id: $0.bot.id, name: $0.bot.name) }
                case HomeTabKey.usage:
                    UsageView(model: model)
                default:
                    ThreadsTab(model: model, query: $query, filter: $filter, selected: $selected,
                               open: { above = $0 }, openThread: openThread, newThread: { asking = NewThreadAsk() })
                }
            }
            .frame(maxHeight: .infinity)
            BottomTabs(
                tabs: [
                    HomeTab(key: HomeTabKey.threads, label: "Threads", icon: MousseIcons.chat, badge: unreadThreads),
                    HomeTab(key: HomeTabKey.bots, label: "Bots", icon: MousseIcons.mouse, badge: unreadBots),
                    HomeTab(key: HomeTabKey.usage, label: "Usage", icon: MousseIcons.gauge),
                ],
                selected: tab
            ) {
                selected = []
                tab = $0
            }
        }
        // The tabs stay under the keyboard while searching.
        .ignoresSafeArea(.keyboard, edges: .bottom)
        .background(MousseColor.canvas.ignoresSafeArea())
        .navigationBarHidden(true)
        .modifier(PushLink(route: $above) { shown in
            AboveView(above: shown, model: model, sessions: sessions, pair: pair,
                      then: shown == start.stack.first ? Array(start.stack.dropFirst()) : [])
        })
        .newThreadSheet($asking, model: model) { above = $0 }
        // A link from outside the app, also one that started it, opens here once the home is up.
        .onReceive(LinkInbox.shared.$pending) { link in
            guard let link, let opener, LinkInbox.shared.take(link) else { return }
            opener.open(link, from: nil, push: { above = $0 }, say: { notice = $0 })
        }
        .linkNotice($notice)
    }

    private func openThread(_ row: MobileHomeThread) {
        above = .thread(computer: row.computer, id: row.id, title: row.title)
        model.opened(row)
    }
}

/// The quiet lines above a list for computers that can't be reached now; `bots` for the Bots tab's list.
private struct Unreachable: View {
    let view: MobileHomeView
    var bots = false

    var body: some View {
        ForEach(view.computers.filter { $0.kind != .online && $0.kind != .connecting }, id: \.id) { computer in
            HStack(spacing: 8) {
                IconView(icon: computer.kind == .offline ? MousseIcons.offline : MousseIcons.info, size: 15, color: MousseColor.textMuted)
                Text(words(computer)).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary).lineLimit(1)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, MousseTokens.space4 + 4).padding(.vertical, 6)
            .accessibilityElement(children: .combine)
            .homeRow()
        }
    }

    private func words(_ computer: MobileHomeComputer) -> String {
        switch computer.kind {
        case .offline:
            if bots && view.bots.contains(where: { $0.computer == computer.id }) { return "\(computer.name) is offline · showing saved bots" }
            if !bots && computer.threads > 0 { return "\(computer.name) is offline · showing saved threads" }
            return "\(computer.name) is offline"
        case .updateNeeded: return "\(computer.name) needs an update"
        case .accessDenied: return "\(computer.name) no longer accepts this phone"
        default: return computer.name
        }
    }
}

extension View {
    /// A row of the home's lists: edge to edge on the canvas, no separator.
    func homeRow() -> some View {
        listRowInsets(EdgeInsets())
            .listRowBackground(MousseColor.canvas)
            .listRowSeparator(.hidden)
    }

    /// A short note at the bottom of a list that leaves after a few seconds.
    func homeNote(_ note: Binding<String?>) -> some View {
        onChange(of: note.wrappedValue) { text in
            // The note shows at the bottom, which stays under the keyboard while searching: put the keyboard away.
            guard text != nil else { return }
            UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
        }
        .task(id: note.wrappedValue) {
            guard note.wrappedValue != nil else { return }
            try? await Task.sleep(nanoseconds: 3_500_000_000)
            if !Task.isCancelled { note.wrappedValue = nil }
        }
    }
}

/// A Mousse icon as a menu or swipe-action label.
private func actionLabel(_ title: String, _ icon: MousseIcon) -> some View {
    Label { Text(title) } icon: { Image(uiImage: icon.image()) }
}

private struct ThreadsTab: View {
    @ObservedObject var model: HomeModel
    @Binding var query: String
    @Binding var filter: String
    @Binding var selected: [String]
    let open: (Above) -> Void
    let openThread: (MobileHomeThread) -> Void
    let newThread: () -> Void
    @State private var asking: MobileHomeThread?
    @State private var note: String?

    var body: some View {
        let view = model.view
        let several = model.several
        let needle = query.trimmingCharacters(in: .whitespaces).lowercased()
        let shown = view.threads.filter { row in
            let passes: Bool
            switch filter {
            case HomeFilter.unread: passes = row.unread
            case HomeFilter.needs: passes = row.activity == "Input"
            case HomeFilter.working: passes = row.activity == "Working"
            case let key where key.hasPrefix("p:"): passes = row.projectKey == String(key.dropFirst(2))
            default: passes = true
            }
            return passes && (needle.isEmpty || row.title.lowercased().contains(needle)
                || (row.project ?? "").lowercased().contains(needle) || row.computerName.lowercased().contains(needle))
        }
        let bots = needle.isEmpty ? [] : view.bots.filter { $0.bot.name.lowercased().contains(needle) }
        let project = filter.hasPrefix("p:") ? view.projects.first { $0.key == String(filter.dropFirst(2)) } : nil
        EveryNow { now in
            List {
                SearchField(label: "Search threads and bots", text: $query)
                    .padding(.horizontal, MousseTokens.space4).padding(.vertical, MousseTokens.space2)
                    .homeRow()
                FilterChipRow(chips: chips(view), selected: filter) { filter = $0 }
                    .padding(.bottom, MousseTokens.space2)
                    .homeRow()
                if let project, project.places.count > 1 {
                    Text("On \(project.places.map(\.computerName).joined(separator: " and "))")
                        .font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                        .padding(.horizontal, MousseTokens.space4 + 4).padding(.vertical, 4)
                        .homeRow()
                }
                if !view.archived.isEmpty && filter == HomeFilter.all && needle.isEmpty {
                    ArchivedRow(count: view.archived.count) { open(.archived) }.homeRow()
                }
                Unreachable(view: view)
                if !bots.isEmpty {
                    SectionLabel(text: "Bots").padding(.leading, MousseTokens.space4).padding(.top, MousseTokens.space3).homeRow()
                    ForEach(bots, id: \.key) { bot in
                        BotRow(bot: bot, home: model.home, now: now, several: several) {
                            if bot.available {
                                open(.bot(computer: bot.computer, id: bot.bot.id, name: bot.bot.name))
                            } else {
                                note = "\(bot.computerName) is offline. Its bots open when it’s back."
                            }
                        }
                        .homeRow()
                    }
                    SectionLabel(text: "Threads").padding(.leading, MousseTokens.space4).padding(.top, MousseTokens.space3).homeRow()
                }
                if shown.isEmpty && view.loading {
                    SkeletonRows(count: 6).padding(.horizontal, MousseTokens.space4).homeRow()
                } else if shown.isEmpty && view.threads.isEmpty {
                    BrandEmpty(title: "What should we build?", message: "Start a thread in any project on any of your computers.",
                               action: "New thread", onAction: newThread)
                        .homeRow()
                } else if shown.isEmpty {
                    Text(needle.isEmpty ? "Nothing here." : "No threads match.").font(MousseType.callout)
                        .foregroundStyle(MousseColor.textSecondary).padding(MousseTokens.space5).homeRow()
                }
                ForEach(shown, id: \.key) { row in
                    threadRow(row, now: now, several: several)
                }
                // Room to scroll the last row out from under the New button.
                Color.clear.frame(height: 88).homeRow()
            }
            .listStyle(.plain)
            .mousseList()
            .environment(\.defaultMinListRowHeight, 1)
            .refreshable {
                model.home.refresh()
                try? await Task.sleep(nanoseconds: 1_500_000_000)
            }
        }
        .overlay(alignment: .bottomTrailing) {
            VStack(alignment: .trailing, spacing: MousseTokens.space3) {
                if let note {
                    Text(note).font(MousseType.footnote).foregroundStyle(MousseColor.text)
                        .padding(.horizontal, 14).padding(.vertical, 10)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .lit(RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous), fill: MousseColor.elevated)
                        .transition(.opacity)
                }
                if selected.isEmpty { MousseFab(icon: MousseIcons.plus, label: "New thread", onClick: newThread) }
            }
            .padding(MousseTokens.space4)
        }
        .homeNote($note)
        .alert("Archive while it works?", isPresented: Binding(get: { asking != nil }, set: { if !$0 { asking = nil } }),
               presenting: asking) { row in
            Button("Cancel", role: .cancel) {}
            Button("Archive", role: .destructive) { archive(row, force: true) }
        } message: { row in
            Text("“\(row.title)” is working on \(row.computerName). Archiving stops it.")
        }
    }

    private func chips(_ view: MobileHomeView) -> [FilterChip] {
        [
            FilterChip(key: HomeFilter.all, label: "All"),
            FilterChip(key: HomeFilter.unread, label: "Unread", count: view.threads.filter(\.unread).count),
            FilterChip(key: HomeFilter.needs, label: "Needs you", count: view.threads.filter { $0.activity == "Input" }.count),
            FilterChip(key: HomeFilter.working, label: "Working", count: view.threads.filter { $0.activity == "Working" }.count),
        ] + view.projects.filter { $0.threads > 0 }.prefix(12).map { FilterChip(key: "p:" + $0.key, label: $0.name) }
    }

    @ViewBuilder private func threadRow(_ row: MobileHomeThread, now: Int64, several: Bool) -> some View {
        let selecting = !selected.isEmpty
        let isSelected = selected.contains(row.key)
        ThreadRow(row: row, now: now, several: several, selected: isSelected, onClick: {
            if selecting { toggle(row) }
            else if row.available { openThread(row) }
            else { note = "\(row.computerName) is offline. Its threads open when it’s back." }
        }, onLongClick: selecting ? { toggle(row) } : nil)
        .homeRow()
        .swipeActions(edge: .trailing, allowsFullSwipe: true) {
            if row.available && !selecting {
                Button {
                    if row.activity == "Working" { asking = row } else { archive(row, force: false) }
                } label: { actionLabel("Archive", MousseIcons.archive) }
                .tint(MousseColor.accentDeep)
            }
        }
        .modifier(RowMenu(enabled: !selecting) {
            Button { toggle(row) } label: { actionLabel("Select", MousseIcons.check) }
            if row.available {
                Button {
                    let home = model.home
                    Task { _ = await home.setPinned(computer: row.computer, thread: row.id, pinned: !row.pinned) }
                } label: { actionLabel(row.pinned ? "Unpin" : "Pin", MousseIcons.pin) }
                if row.unread {
                    Button {
                        let home = model.home
                        Task { _ = await home.markSeen(computer: row.computer, thread: row.id) }
                    } label: { actionLabel("Mark read", MousseIcons.check) }
                }
                Button {
                    if row.activity == "Working" { asking = row } else { archive(row, force: false) }
                } label: { actionLabel("Archive", MousseIcons.archive) }
            }
        })
    }

    private func toggle(_ row: MobileHomeThread) {
        if let index = selected.firstIndex(of: row.key) { selected.remove(at: index) } else { selected.append(row.key) }
    }

    private func archive(_ row: MobileHomeThread, force: Bool) {
        let home = model.home
        Task {
            if let failure = await home.setArchived(computer: row.computer, thread: row.id, archived: true, force: force) {
                note = failure.reason
            }
        }
    }
}

/// The row's long-press menu, off while rows are being selected (a long press then selects).
private struct RowMenu<Items: View>: ViewModifier {
    let enabled: Bool
    @ViewBuilder let items: () -> Items

    func body(content: Content) -> some View {
        if enabled { content.contextMenu { items() } } else { content }
    }
}

/// What a thread is doing, in the core's words: the mark and the line desktop shows.
private func statusLine(_ row: MobileHomeThread, now: Int64) -> (status: ThreadStatus, text: String)? {
    guard let status = ThreadStatus(activity: row.activity) else { return nil }
    if row.activity == "Working" {
        return (status, row.since.map { "Working \(spanOf($0, now: now))" } ?? "Working")
    }
    return (status, status.label)
}

struct ThreadRow: View {
    let row: MobileHomeThread
    let now: Int64
    let several: Bool
    var selected = false
    let onClick: () -> Void
    var onLongClick: (() -> Void)? = nil

    var body: some View {
        let status = statusLine(row, now: now)
        let place = [row.project ?? "No project", several ? row.computerName : nil].compactMap { $0 }.joined(separator: " · ")
        let label = [row.title, status?.text, place, row.unread ? "unread" : nil, row.pinned ? "pinned" : nil,
                     row.available ? nil : "\(row.computerName) offline"].compactMap { $0 }.joined(separator: ", ")
        ChatRow(title: row.title, time: ageOf(row.updated, now: now), timeAccent: row.unread, label: label,
                dimmed: !row.available, selected: selected, onClick: onClick, onLongClick: onLongClick) {
            ProjectAvatar(monogram: row.monogram, hue: row.project == nil ? nil : Int(row.hue))
        } line: {
            if let status, row.available {
                StatusMark(status: status.status)
                Text(status.text).font(MousseType.callout).foregroundStyle(status.status.tone.color).lineLimit(1)
                    .fixedSize().padding(.leading, 5)
                Text(" · ").font(MousseType.callout).foregroundStyle(MousseColor.textMuted).fixedSize()
            }
            // The thread's chosen model, as its provider's mark (desktop's row details); none until one is chosen.
            if row.provider != nil || row.model != nil {
                IconView(icon: providerIcon(row.provider, model: row.model), size: 14, color: MousseColor.textSecondary)
                    .padding(.trailing, 5)
            }
            RowLine(text: place)
        } trailing: {
            HStack(spacing: 6) {
                if row.pinned { IconView(icon: MousseIcons.pin, size: 16, color: MousseColor.textMuted) }
                if row.unread { UnreadBadge() }
            }
        }
        .background(MousseColor.canvas)
    }
}

private struct SelectionActions: View {
    @ObservedObject var model: HomeModel
    @Binding var selected: [String]

    var body: some View {
        let rows = model.view.threads.filter { selected.contains($0.key) && $0.available }
        let allPinned = !rows.isEmpty && rows.allSatisfy(\.pinned)
        let archivable = rows.filter { $0.activity != "Working" }
        let home = model.home
        SelectionBar(count: selected.count, onClose: { selected = [] }) {
            IconButton(icon: MousseIcons.pin, label: allPinned ? "Unpin" : "Pin", color: MousseColor.text) {
                Task { for row in rows { _ = await home.setPinned(computer: row.computer, thread: row.id, pinned: !allPinned) } }
                selected = []
            }
            .disabled(rows.isEmpty).opacity(rows.isEmpty ? 0.4 : 1)
            if rows.contains(where: \.unread) {
                IconButton(icon: MousseIcons.check, label: "Mark read", color: MousseColor.text) {
                    Task { for row in rows where row.unread { _ = await home.markSeen(computer: row.computer, thread: row.id) } }
                    selected = []
                }
            }
            // A working thread is not archived from a batch: it would stop. Swipe it to be asked.
            IconButton(icon: MousseIcons.archive, label: "Archive", color: MousseColor.text) {
                Task { for row in archivable { _ = await home.setArchived(computer: row.computer, thread: row.id, archived: true, force: false) } }
                selected = []
            }
            .disabled(archivable.isEmpty).opacity(archivable.isEmpty ? 0.4 : 1)
        }
    }
}

struct BotRow: View {
    let bot: MobileHomeBot
    let home: MobileHome
    let now: Int64
    let several: Bool
    let onClick: () -> Void

    var body: some View {
        let row = bot.bot
        let line: (text: String, tone: Tone) = {
            if row.needsOwner || row.state == "needs_you" || row.state == "stuck" { return (row.status ?? "Needs you", .warning) }
            if row.state == "working" { return (row.status ?? "Working…", .accent) }
            if let last = row.lastText { return ((row.lastFromOwner ? "You: " : "") + last, .neutral) }
            return (row.description ?? "", .neutral)
        }()
        let label = [row.name, line.text, several ? bot.computerName : nil, row.unread > 0 ? "\(row.unread) unread" : nil]
            .compactMap { $0 }.joined(separator: ", ")
        ChatRow(title: row.name, time: row.lastAt.flatMap { ageOf($0, now: now) }, timeAccent: row.unread > 0, label: label,
                dimmed: !bot.available, onClick: onClick) {
            HomeBotFace(home: home, bot: bot)
        } line: {
            RowLine(text: line.text, color: line.tone.color)
            if several {
                Text(" · \(bot.computerName)").font(MousseType.callout).foregroundStyle(MousseColor.textMuted).lineLimit(1)
                    .fixedSize()
            }
        } trailing: {
            if row.unread > 0 { UnreadBadge(count: Int(row.unread)) }
        }
        .background(MousseColor.canvas)
    }
}

/// A bot's own picture through the home, in the bounded picture cache, as `LoadedBotFace` reads it in a chat.
private struct HomeBotFace: View {
    let home: MobileHome
    let bot: MobileHomeBot
    @State private var picture: UIImage?

    var body: some View {
        let row = bot.bot
        let key = BotFace.key(owner: bot.computer, row: row)
        BotFace(row: row, picture: picture, size: 48, motion: bot.available ? .blink : .still)
            .task(id: key + (row.faceDrawn ? "/drawn" : "") + (bot.available ? "" : "/away")) {
                if let cached = threadPictures.object(forKey: key as NSString) {
                    picture = cached
                    return
                }
                guard !row.faceDrawn, bot.available, let bytes = await home.face(computer: bot.computer, bot: row.id),
                      !Task.isCancelled else { return }
                picture = cachePicture(bytes, key: key)
            }
    }
}

private struct BotsTab: View {
    @ObservedObject var model: HomeModel
    @Binding var query: String
    let open: (MobileHomeBot) -> Void
    @State private var note: String?

    var body: some View {
        let view = model.view
        let several = model.several
        let needle = query.trimmingCharacters(in: .whitespaces).lowercased()
        let bots = view.bots.filter {
            needle.isEmpty || $0.bot.name.lowercased().contains(needle) || $0.computerName.lowercased().contains(needle)
        }
        EveryNow { now in
            List {
                SearchField(label: "Search bots", text: $query)
                    .padding(.horizontal, MousseTokens.space4).padding(.vertical, MousseTokens.space2)
                    .homeRow()
                Unreachable(view: view, bots: true)
                if bots.isEmpty && view.botsLoading {
                    SkeletonRows(count: 4).padding(.horizontal, MousseTokens.space4).homeRow()
                } else if bots.isEmpty && view.bots.isEmpty {
                    BrandEmpty(title: "No bots yet", message: view.botsReason ?? "Bots your computers share with this phone show up here.") {
                        BotFace(row: mascot, picture: nil, size: 88)
                    }
                    .homeRow()
                } else if bots.isEmpty {
                    Text("No bots match.").font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
                        .padding(MousseTokens.space5).homeRow()
                }
                ForEach(bots, id: \.key) { bot in
                    BotRow(bot: bot, home: model.home, now: now, several: several) {
                        if bot.available { open(bot) } else { note = "\(bot.computerName) is offline. Its bots open when it’s back." }
                    }
                    .homeRow()
                }
                if let note { SheetNote(text: note).homeRow() }
            }
            .listStyle(.plain)
            .mousseList()
            .environment(\.defaultMinListRowHeight, 1)
            .refreshable {
                model.home.refresh()
                try? await Task.sleep(nanoseconds: 1_500_000_000)
            }
        }
        .homeNote($note)
    }
}

/// The clay mascot for empty bot lists: the Mousse bot in its idle pose.
private let mascot = MobileBotRow(
    id: "mascot", name: "Mousse", colour: 0x9150FF,
    appearance: #"{"kind":"mousse","colour":"purple","eyes":"round","accessory":"none"}"#,
    faceLayers: ["mousse-idle-body-purple.webp", "mousse-idle-eyes-round-white.webp"],
    description: nil, status: nil, state: "idle", lastOutcome: nil, faceDrawn: false)

/// The archived threads: swipe one to bring it back.
struct ArchivedView: View {
    @ObservedObject var model: HomeModel
    let sessions: MobileSessions
    let pair: () -> Void
    @State private var above: Above?
    @State private var note: String?

    var body: some View {
        let view = model.view
        let several = model.several
        EveryNow { now in
            List {
                if view.archived.isEmpty {
                    StateView(icon: MousseIcons.archive, title: "Nothing archived").homeRow()
                }
                ForEach(view.archived, id: \.key) { row in
                    ThreadRow(row: row, now: now, several: several) {
                        if row.available {
                            above = .thread(computer: row.computer, id: row.id, title: row.title)
                            model.opened(row)
                        } else {
                            note = "\(row.computerName) is offline."
                        }
                    }
                    .homeRow()
                    .swipeActions(edge: .trailing, allowsFullSwipe: true) {
                        if row.available {
                            Button { unarchive(row) } label: { actionLabel("Unarchive", MousseIcons.archive) }
                                .tint(MousseColor.accentDeep)
                        }
                    }
                    .modifier(RowMenu(enabled: row.available) {
                        Button { unarchive(row) } label: { actionLabel("Unarchive", MousseIcons.archive) }
                    })
                }
                if let note { SheetNote(text: note).homeRow() }
            }
            .listStyle(.plain)
            .mousseList()
            .environment(\.defaultMinListRowHeight, 1)
        }
        .homeNote($note)
        .navigationTitle("Archived")
        .navigationBarTitleDisplayMode(.inline)
        .mousseDetailBar()
        .modifier(PushLink(route: $above) { AboveView(above: $0, model: model, sessions: sessions, pair: pair) })
    }

    private func unarchive(_ row: MobileHomeThread) {
        let home = model.home
        Task {
            if let failure = await home.setArchived(computer: row.computer, thread: row.id, archived: false, force: false) {
                note = failure.reason
            }
        }
    }
}
