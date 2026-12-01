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

extension EnvironmentValues {
    /// Opens a thread over the current screen; Back comes back. Absent outside `opensThreadLinks(sessions:computer:)`.
    var openThread: ((ThreadToOpen) -> Void)? {
        get { self[OpenThreadKey.self] }
        set { self[OpenThreadKey.self] = newValue }
    }
}

/**
 * The screen of one computer's text (a thread, a bot chat): a `mousse://` link tapped in it, as a chip under a message
 * or as words in the text (through `openURL`), opens in the app through the home's `LinkOpener` (MessageLinks.swift),
 * with this computer as where a plain thread id lives. A Mousse address never reaches the browser, even one the phone
 * can't read. A row of the bot panel opens its thread over this screen. Each opened screen can open more; Back goes back
 * one at a time.
 */
private struct ThreadLinkHost: ViewModifier {
    let sessions: MobileSessions
    let computer: String
    @Environment(\.linkOpener) private var opener
    @State private var opened: Above?
    @State private var notice: LinkNotice?

    @MainActor private func open(_ link: MobileLink) {
        if let opener {
            opener.open(link, from: computer, push: { opened = $0 }, say: { notice = $0 })
        } else if let thread = link.thread, thread.node == nil {
            opened = .thread(computer: computer, id: thread.thread, title: link.label ?? "Thread")
        }
    }

    func body(content: Content) -> some View {
        content
            .environment(\.openThread, { opened = .thread(computer: $0.computer, id: $0.thread, title: $0.title) })
            .environment(\.linkSource, computer)
            .environment(\.linkPush, { opened = $0 })
            .environment(\.linkSay, { notice = $0 })
            .environment(\.openURL, OpenURLAction { url in
                guard url.scheme?.lowercased() == "mousse" else { return .systemAction }
                if let link = parseMousseLink(href: url.absoluteString) { open(link) }
                return .handled
            })
            .background {
                NavigationLink(isActive: Binding(get: { opened != nil }, set: { if !$0 { opened = nil } })) {
                    if let opened { destination(opened) }
                } label: { EmptyView() }
            }
            .linkNotice($notice)
    }

    @MainActor @ViewBuilder private func destination(_ above: Above) -> some View {
        if let opener {
            AboveView(above: above, model: opener.model, sessions: sessions, pair: opener.pair)
        } else if case let .thread(owner, id, title) = above {
            let name = sessions.statuses().computers.first { $0.identity == owner }?.name ?? ""
            ThreadView(sessions: sessions, computer: owner, computerName: name,
                       thread: MobileThreadRow(id: id, title: title, project: nil, activity: nil, updatedAt: nil))
        }
    }
}

extension View {
    /// Links in this screen open over it (see `ThreadLinkHost`).
    func opensThreadLinks(sessions: MobileSessions, computer: String) -> some View {
        modifier(ThreadLinkHost(sessions: sessions, computer: computer))
    }

    /// Why a link didn't open, with its address to copy.
    func linkNotice(_ notice: Binding<LinkNotice?>) -> some View {
        alert(notice.wrappedValue?.title ?? "", isPresented: Binding(get: { notice.wrappedValue != nil },
                                                                     set: { if !$0 { notice.wrappedValue = nil } }),
              presenting: notice.wrappedValue) { shown in
            Button("Copy link") { UIPasteboard.general.string = shown.href }
            Button("OK", role: .cancel) {}
        } message: { shown in
            Text(shown.text)
        }
    }
}
