import SwiftUI

/// A `mousse://` link that reached the app from outside (a browser, notes, another chat), held until the home is up,
/// then opened there. Only a thread or bot link waits here; a pairing link goes straight to pairing (MousseApp.swift).
/// The newest link wins, and one the home doesn't take within a minute (it came before this phone was paired) is
/// dropped rather than opened at a surprising time. The same rules as Android's LinkInbox (MessageLinks.kt).
@MainActor
final class LinkInbox: ObservableObject {
    static let shared = LinkInbox()
    @Published private(set) var pending: MobileLink?
    private var postedAt = Date.distantPast

    func post(_ link: MobileLink) {
        postedAt = Date()
        pending = link
    }

    /// Takes `link`, the value `$pending` just sent, and says whether it is still to be opened. `$pending` sends before
    /// the value is stored, so it is cleared after this change ends; clearing it now would be overwritten by the link.
    func take(_ link: MobileLink) -> Bool {
        let fresh = Date().timeIntervalSince(postedAt) < 60
        DispatchQueue.main.async { [weak self] in
            if self?.pending?.href == link.href { self?.pending = nil }
        }
        return fresh
    }
}

/// Why a link doesn't open on the phone, with its address to copy.
struct LinkNotice: Identifiable {
    let id = UUID()
    let title: String
    let text: String
    let href: String
}

private struct LinkOpenerKey: EnvironmentKey {
    static let defaultValue: LinkOpener? = nil
}

extension EnvironmentValues {
    /// Opens links and says how their places stand, for the whole home. Absent outside it (demo screens of parts).
    var linkOpener: LinkOpener? {
        get { self[LinkOpenerKey.self] }
        set { self[LinkOpenerKey.self] = newValue }
    }
}

/**
 * Where links go. A thread link opens the thread over the screen it was tapped on (Back comes back): a thread the home
 * lists opens at once; any other (hidden, a subagent, on another of the person's computers) is asked for by id on the
 * computers this phone is paired with, and opens on the one that has it. A bot link opens that bot's chat, a pairing
 * link pairing. Whatever can't open on the phone says why, never nothing. Following a link never does more than
 * navigate. The same rules as Android's LinkOpener (MessageLinks.kt).
 */
@MainActor
final class LinkOpener: ObservableObject {
    let links: MobileThreadLinks
    let model: HomeModel
    let sessions: MobileSessions
    let pair: () -> Void
    let pairWith: (URL) -> Void
    /// The address being looked up after a tap, so its chip can say so.
    @Published private(set) var opening: String?
    @Published private var peeks: [String: MobileThreadPeek] = [:]
    /// When each link's thread was last asked for, the most recent `kept` only.
    private var asked: [String: Date] = [:]
    private static let kept = 128

    init(links: MobileThreadLinks, model: HomeModel, sessions: MobileSessions, pair: @escaping () -> Void,
         pairWith: @escaping (URL) -> Void) {
        self.links = links
        self.model = model
        self.sessions = sessions
        self.pair = pair
        self.pairWith = pairWith
    }

    private var view: MobileHomeView { model.view }

    /// How a link's chip looks now. Reading it asks for an unlisted thread once, and the chip updates when it's known.
    func look(_ link: MobileLink, from: String?) -> LinkChipLook {
        switch link.kind {
        case .thread:
            return threadLook(link, from: from)
        case .bot:
            let row = link.bot.flatMap { bot in view.bots.first { $0.bot.id == bot.bot } }
            return LinkChipLook(icon: MousseIcons.bot, label: link.label ?? row?.bot.name ?? "A bot", quiet: row == nil)
        case .pair:
            return LinkChipLook(icon: MousseIcons.link, label: link.label ?? "Pairing link")
        case .other:
            return LinkChipLook(icon: MousseIcons.computer, label: link.label ?? "Mousse link", status: "On computer", quiet: true)
        }
    }

    private func threadLook(_ link: MobileLink, from: String?) -> LinkChipLook {
        guard let thread = link.thread else { return LinkChipLook(icon: MousseIcons.chat, label: link.label ?? "A thread") }
        let on = thread.node == nil ? from : nil
        let row = listed(thread.thread, on: on)
        let peek = row == nil ? peek(thread.thread, on: on) : nil
        let words = link.label ?? row?.title ?? peek?.title ?? (thread.node != nil ? "A thread on another computer" : "A thread")
        if opening == link.href { return LinkChipLook(icon: MousseIcons.chat, label: words, status: "Opening") }
        switch peek?.reach {
        case .notHere?:
            return thread.node != nil
                ? LinkChipLook(icon: MousseIcons.computer, label: words, status: "Other computer", quiet: true)
                : LinkChipLook(icon: MousseIcons.lock, label: words, status: "Can’t open here", quiet: true)
        case .unreachable?, .refused?:
            return LinkChipLook(icon: MousseIcons.offline, label: words, status: peek?.failure?.label, quiet: true)
        default:
            let status = ThreadStatus(activity: row?.activity ?? peek?.activity)
            let archived = row.map { row in view.archived.contains { $0.key == row.key } } ?? false
            return LinkChipLook(icon: MousseIcons.chat, label: words, status: status?.label ?? (archived ? "Archived" : nil),
                                tone: status?.tone ?? .neutral)
        }
    }

    /// Opens `link`: `push` puts a screen over the one it was tapped on, `say` shows why it can't open here.
    func open(_ link: MobileLink, from: String?, push: @escaping (Above) -> Void, say: @escaping (LinkNotice) -> Void) {
        switch link.kind {
        case .thread:
            openThread(link, from: from, push: push, say: say)
        case .bot:
            guard let bot = link.bot else { return }
            let row = view.bots.first { $0.bot.id == bot.bot && (from == nil || $0.computer == from) }
                ?? view.bots.first { $0.bot.id == bot.bot }
            if let row, row.available {
                push(.bot(computer: row.computer, id: row.bot.id, name: row.bot.name))
            } else if let row {
                say(LinkNotice(title: row.bot.name, text: "\(row.computerName) is offline, so \(row.bot.name)’s chat can’t open now.",
                               href: link.href))
            } else {
                say(LinkNotice(title: link.label.map { "@\($0)" } ?? "A bot",
                               text: "This bot isn’t shared with this phone. Open it in Mousse on your computer, or share it with this phone there.",
                               href: link.href))
            }
        case .pair:
            if let url = URL(string: link.href) { pairWith(url) }
        case .other:
            say(LinkNotice(title: "Open on your computer", text: "This link opens in Mousse on a computer, not on the phone.",
                           href: link.href))
        }
    }

    private func openThread(_ link: MobileLink, from: String?, push: @escaping (Above) -> Void,
                            say: @escaping (LinkNotice) -> Void) {
        guard let thread = link.thread else { return }
        let on = thread.node == nil ? from : nil
        // Only navigation: opening a thread from a link doesn't mark it seen, as on Android.
        if let row = listed(thread.thread, on: on) {
            push(.thread(computer: row.computer, id: row.id, title: row.title))
            return
        }
        guard opening != link.href else { return }
        opening = link.href
        let links = links
        Task {
            defer { opening = nil }
            // A link opened from outside the app may come before any computer is connected: wait a little for one.
            var peek = await links.peek(computer: on, thread: thread.thread)
            var waited = 0
            while peek.reach == .unreachable, waited < 12, connecting {
                try? await Task.sleep(nanoseconds: 500_000_000)
                waited += 1
                peek = await links.peek(computer: on, thread: thread.thread)
            }
            keep(key(thread.thread, on), peek)
            let computer = peek.computer
            let name = computer.flatMap { id in view.computers.first { $0.id == id }?.name } ?? "Its computer"
            switch peek.reach {
            case .readable:
                if let computer { push(.thread(computer: computer, id: thread.thread, title: peek.title ?? link.label ?? "Thread")) }
            case .notHere:
                say(thread.node != nil
                    ? LinkNotice(title: "A thread on another computer",
                                 text: "It’s on one of your computers this phone isn’t paired with, or that doesn’t share it. Open it in Mousse on that computer, or pair this phone with it.",
                                 href: link.href)
                    : LinkNotice(title: "Can’t open this thread here",
                                 text: "\(on != nil ? name : "No computer paired with this phone") doesn’t let the phone read it. It may be private, part of a bot’s own work, or deleted. Open it in Mousse on your computer.",
                                 href: link.href))
            case .unreachable:
                let state = (peek.failure?.label ?? "Offline").lowercased()
                say(LinkNotice(title: "Can’t reach \(computer != nil ? name : "your computers")",
                               text: "\(computer != nil ? name : "No paired computer") is \(state) now. Try again when it’s connected.",
                               href: link.href))
            case .refused:
                let why = peek.failure?.label.lowercased() ?? "access denied"
                say(LinkNotice(title: "Can’t open this thread here",
                               text: "\(name) refused this phone (\(why)). Check this phone in Mousse on that computer, Settings, Devices.",
                               href: link.href))
            }
        }
    }

    private var connecting: Bool { view.computers.contains { $0.kind == .connecting } }

    private func listed(_ thread: String, on computer: String?) -> MobileHomeThread? {
        (view.threads + view.archived).first { $0.id == thread && (computer == nil || $0.computer == computer) && $0.available }
    }

    /// What is known of a thread, asking for it when it hasn't been asked for lately: a kept answer is asked for again
    /// after 20 seconds, one that couldn't be had (offline, connecting) after 3.
    private func peek(_ thread: String, on computer: String?) -> MobileThreadPeek? {
        let key = key(thread, computer)
        let known = peeks[key]
        let settled = known.map { $0.reach == .readable || $0.reach == .notHere } ?? true
        if asked[key].map({ Date().timeIntervalSince($0) > (settled ? 20 : 3) }) ?? true {
            asked[key] = Date()
            let links = links
            Task { keep(key, await links.peek(computer: computer, thread: thread)) }
        }
        return known
    }

    private func keep(_ key: String, _ peek: MobileThreadPeek) {
        if asked[key] == nil { asked[key] = Date() }
        while asked.count > Self.kept, let oldest = asked.min(by: { $0.value < $1.value })?.key { asked[oldest] = nil }
        var next = peeks.filter { asked[$0.key] != nil }
        next[key] = peek
        peeks = next
    }

    private func key(_ thread: String, _ computer: String?) -> String { (computer ?? "") + "\u{1f}" + thread }
}

/// What the phone knows of a linked thread from the screen it is on: a bot's own title and state for a thread it started.
struct LinkedThread {
    let title: String
    var status: String? = nil
    var tone: Tone = .neutral
}

private struct LinkSourceKey: EnvironmentKey {
    static let defaultValue: String? = nil
}

private struct LinkPushKey: EnvironmentKey {
    static let defaultValue: ((Above) -> Void)? = nil
}

private struct LinkSayKey: EnvironmentKey {
    static let defaultValue: ((LinkNotice) -> Void)? = nil
}

extension EnvironmentValues {
    /// The computer whose text is on screen: a plain `mousse://thread/<id>` in it names a thread there.
    var linkSource: String? {
        get { self[LinkSourceKey.self] }
        set { self[LinkSourceKey.self] = newValue }
    }

    /// Puts a screen over the one a link was tapped on (ThreadLinks.swift).
    var linkPush: ((Above) -> Void)? {
        get { self[LinkPushKey.self] }
        set { self[LinkPushKey.self] = newValue }
    }

    /// Says why a link doesn't open on the phone, on the screen it was tapped on.
    var linkSay: ((LinkNotice) -> Void)? {
        get { self[LinkSayKey.self] }
        set { self[LinkSayKey.self] = newValue }
    }
}

/// The places a message links to, each a chip under it (`LinkChip`): a thread with its title and how it stands, a bot,
/// or a link only a computer opens. Nothing outside a home, or for a message without links.
struct MessageLinkRows: View {
    let text: String
    var describe: (MobileThreadLink) -> LinkedThread? = { _ in nil }
    @Environment(\.linkOpener) private var opener

    var body: some View {
        if let opener, text.range(of: mousseScheme, options: .caseInsensitive) != nil {
            LinkRowsBody(opener: opener, links: messageLinks(text: text), describe: describe)
        }
    }
}

private struct LinkRowsBody: View {
    @ObservedObject var opener: LinkOpener
    let links: [MobileLink]
    let describe: (MobileThreadLink) -> LinkedThread?
    @Environment(\.linkSource) private var from
    @Environment(\.linkPush) private var push
    @Environment(\.linkSay) private var say

    var body: some View {
        if !links.isEmpty, let push, let say {
            VStack(alignment: .leading, spacing: 4) {
                ForEach(links, id: \.href) { link in
                    LinkChip(look: look(link), href: link.href) { opener.open(link, from: from, push: push, say: say) }
                }
            }
        }
    }

    /// The bot's own word for a thread it started, else what the phone knows or learns of it by id.
    @MainActor private func look(_ link: MobileLink) -> LinkChipLook {
        let base = opener.look(link, from: from)
        guard let thread = link.thread, let known = describe(thread), base.status != "Opening" else { return base }
        return LinkChipLook(icon: base.icon, label: link.label ?? known.title, status: known.status ?? base.status,
                            tone: known.status != nil ? known.tone : base.tone, quiet: base.quiet)
    }
}
