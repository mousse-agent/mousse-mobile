import SwiftUI

/// A thread to open over the current screen: on which computer, its id there, and a title to show while it loads.
struct ThreadToOpen: Equatable {
    let computer: String
    let thread: String
    let title: String
}

private struct OpenThreadKey: EnvironmentKey {
    static let defaultValue: ((ThreadToOpen) -> Void)? = nil
}

private struct OpenLinkKey: EnvironmentKey {
    static let defaultValue: ((MobileThreadLink) -> Void)? = nil
}

extension EnvironmentValues {
    /// Opens a thread over the current screen; Back comes back. Absent outside `opensThreadLinks(sessions:computer:)`.
    var openThread: ((ThreadToOpen) -> Void)? {
        get { self[OpenThreadKey.self] }
        set { self[OpenThreadKey.self] = newValue }
    }

    /// Opens a linked thread with its best known title, as a tapped link does.
    var openLink: ((MobileThreadLink) -> Void)? {
        get { self[OpenLinkKey.self] }
        set { self[OpenLinkKey.self] = newValue }
    }
}

/// The computer a link's thread is on: the one the message came from. A `<node>:<id>` link names a thread of another of
/// the person's computers by its desktop node id, which no paired computer tells a phone yet (docs/phone-bot-panel.md,
/// gap 6), so it can't be opened here.
func threadComputer(current: String, link: MobileThreadLink) -> String? {
    link.node == nil ? current : nil
}

/// Opens threads over a screen: a `mousse://thread/…` link tapped in any message (through `openURL`, so the Markdown
/// renderer needs no change), a row of the bot panel, or a link row. Each opened thread can open more; Back goes back one
/// at a time. A link to a thread on another of the person's computers says it can't open here yet.
private struct ThreadLinkHost: ViewModifier {
    let sessions: MobileSessions
    let computer: String
    /// The bot's own name for a linked thread it started, when the link has no words of its own.
    let titleOf: (MobileThreadLink) -> String?
    @State private var opened: ThreadToOpen?
    @State private var elsewhere = false

    private func open(_ link: MobileThreadLink) {
        if let owner = threadComputer(current: computer, link: link) {
            opened = ThreadToOpen(computer: owner, thread: link.thread, title: link.label ?? titleOf(link) ?? "Thread")
        } else {
            elsewhere = true
        }
    }

    func body(content: Content) -> some View {
        content
            .environment(\.openThread, { opened = $0 })
            .environment(\.openLink, { open($0) })
            .environment(\.openURL, OpenURLAction { url in
                guard let link = parseThreadLink(href: url.absoluteString) else { return .systemAction }
                open(link)
                return .handled
            })
            .background {
                NavigationLink(isActive: Binding(get: { opened != nil }, set: { if !$0 { opened = nil } })) {
                    if let opened {
                        let owner = sessions.statuses().computers.first { $0.identity == opened.computer }
                        ThreadView(sessions: sessions, computer: opened.computer, computerName: owner?.name ?? "",
                                   thread: MobileThreadRow(id: opened.thread, title: opened.title, project: nil, activity: nil, updatedAt: nil))
                    }
                } label: { EmptyView() }
            }
            .alert("A thread on another computer", isPresented: $elsewhere) {
                Button("OK", role: .cancel) {}
            } message: {
                Text("It runs on another of your computers, which the phone can’t open yet. Open it in Mousse on your computer.")
            }
    }
}

extension View {
    /// Thread links in this screen open their thread over it (see `ThreadLinkHost`).
    func opensThreadLinks(sessions: MobileSessions, computer: String,
                     titleOf: @escaping (MobileThreadLink) -> String? = { _ in nil }) -> some View {
        modifier(ThreadLinkHost(sessions: sessions, computer: computer, titleOf: titleOf))
    }
}

/// What the phone knows of a linked thread: its title, and how it stands when the bot started it.
struct LinkedThread {
    let title: String
    var status: String? = nil
    var tone: Tone = .neutral
}

/// The threads a message links to, each a full-width row under it (at least 44pt), since a link inside text is too small
/// to tap: its title (the link's own words, else the bot's name for it) and, when known, how it stands.
struct ThreadLinkRows: View {
    let links: [MobileThreadLink]
    let describe: (MobileThreadLink) -> LinkedThread?
    @Environment(\.openLink) private var openLink

    var body: some View {
        if let openLink, !links.isEmpty {
            VStack(spacing: 4) {
                ForEach(links, id: \.id) { link in
                    let known = describe(link)
                    Button { openLink(link) } label: {
                        HStack(spacing: 10) {
                            IconView(icon: MousseIcons.chat, size: 18, color: MousseColor.accentText)
                            Text(link.label ?? known?.title ?? "Thread").font(MousseType.subhead)
                                .foregroundStyle(MousseColor.text).lineLimit(1)
                            Spacer(minLength: 4)
                            if let known, let status = known.status { StatusChip(text: status, tone: known.tone) }
                            Chevron()
                        }
                        .padding(.leading, 12).padding(.trailing, 6)
                        .frame(minHeight: 44)
                        .background(MousseColor.sunken, in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityHint("Opens the thread")
                }
            }
        }
    }
}
