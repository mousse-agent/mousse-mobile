import SwiftUI
import ImageIO

struct BotsView: View {
    let sessions: MobileSessions
    let computer: String
    var computerName = ""
    var bot: MobileBotRow? = nil
    @Environment(\.coreObjects) private var core
    @State private var state: MobileBotView?
    @State private var watcher: MobileBots?
    @State private var fault = false
    @State private var composer: MobileComposer?
    @State private var composing = false
    @State private var chatFace: UIImage?
    @State private var outbox: MobileOutbox?
    /// Bots looking happy after a good run, until when.
    @State private var happy: [String: Date] = [:]
    @State private var lastStates = BotStates()
    /// Replies parsed off the main thread grow their rows; until this time each one keeps the end in view.
    @State private var settleUntil = Date.distantPast
    @State private var repliesParsed = 0
    /// The bot's panel (docs/phone-bot-panel.md): pushed from the top bar, the info button or a left swipe on the chat.
    @State private var showingPanel = false
    @State private var section: BotPanelSection = .now
    /// The bot's browser in a small window over the chat.
    @State private var watching = false
    @State private var mini: BrowserShown?
    @State private var started = false
    @Environment(\.botPanelStart) private var panelStart

    private var confirmed: [String] { state?.messages.flatMap(\.sendKeys) ?? [] }
    private var outgoing: [MobileOutgoing] {
        visibleOutgoing(rows: outbox?.rows ?? [], confirmed: confirmed)
    }

    private func confirmOutgoing() {
        if outgoing.count < (outbox?.rows.count ?? 0) { composer?.confirmOutgoing(confirmed: confirmed) }
    }

    private var chatProfile: MobileBotRow? {
        state?.bots.first { $0.id == bot?.id }
    }

    /// Your message in your tinted bubble, or the bot's reply beside its face; each with Copy and any card under it.
    @ViewBuilder private func messageRow(_ message: MobileBotMessage) -> some View {
        if message.owner {
            VStack(alignment: .trailing, spacing: 6) {
                if !message.text.isEmpty {
                    Text(message.text).font(MousseType.body).foregroundStyle(MousseColor.text).textSelection(.enabled)
                        .padding(.horizontal, 14).padding(.vertical, 10)
                        .background(MousseColor.ownerBubble, in: BubbleShape(owner: true))
                        .padding(.leading, 48)
                }
                if let placeholder = message.placeholder { Placeholder(text: placeholder) }
                if !message.text.isEmpty { CopyButton(text: message.text).padding(.trailing, -12) }
                card(message)
            }
            .frame(maxWidth: .infinity, alignment: .trailing)
            .padding(.vertical, 4)
        } else {
            BotReply(profile: chatProfile, picture: chatFace, text: message.text, placeholder: message.placeholder) {
                card(message)
                ThreadLinkRows(links: threadLinks(text: message.text), describe: describe)
                if !message.text.isEmpty { CopyButton(text: message.text).padding(.leading, -12) }
            }
        }
    }

    /// What the bot calls a thread it started, and how it stands, for a link to it.
    private func describe(_ link: MobileThreadLink) -> LinkedThread? {
        guard link.node == nil, let thread = state?.live?.threads.first(where: { $0.id == link.thread }) else { return nil }
        return LinkedThread(title: thread.title, status: thread.label, tone: thread.tone.tone)
    }

    private func openPanel() {
        guard chatProfile != nil else { return }
        showingPanel = true
    }

    /// A bot's ask, question or held action under its message, answered through the bots watch.
    @ViewBuilder private func card(_ message: MobileBotMessage) -> some View {
        if let card = message.card, let watcher {
            BotCardView(card: card) { await watcher.answer(card: card.id, choice: $0) }
        }
    }

    var body: some View {
        Group {
            if bot == nil { list } else { chat }
        }
        .task {
            if let bot {
                composer = core.botComposer(sessions, computer: computer, bot: bot.id)
            }
            do {
                let watcher = try core.bots(sessions, computer: computer, bot: bot?.id)
                self.watcher = watcher
                defer { watcher.stop() }
                await withTaskCancellationHandler {
                    var next = watcher.current()
                    while !Task.isCancelled {
                        state = next
                        next = await watcher.next(after: next.revision)
                    }
                } onCancel: {
                    watcher.stop()
                }
            } catch {
                fault = true
            }
        }
        .onDisappear {
            watcher?.stop()
            watcher = nil
        }
        .onChange(of: state?.revision) { _ in cheer(state?.bots) }
        .task(id: happy.values.min()) {
            guard let next = happy.values.min() else { return }
            try? await Task.sleep(nanoseconds: UInt64(max(0, next.timeIntervalSinceNow) * 1e9))
            guard !Task.isCancelled else { return }
            happy = happy.filter { $0.value > Date() }
        }
    }

    /// Desktop's "done" moment: a bot that was working and is now idle after a good run looks happy for 2.5 s
    /// (botsStore.ts celebrate, BOT_HAPPY_MS).
    private func cheer(_ bots: [MobileBotRow]?) {
        guard let bots else { return }
        let cheered = bots.filter { lastStates.states[$0.id] == "working" && $0.state == "idle" && $0.lastOutcome == "ok" }
        for bot in bots { lastStates.states[bot.id] = bot.state }
        guard !cheered.isEmpty else { return }
        let until = Date().addingTimeInterval(2.5)
        for bot in cheered { happy[bot.id] = until }
    }

    private var list: some View {
        List {
            if fault {
                StateView(icon: MousseIcons.alert, title: "Couldn’t load bots.", tone: .danger).plainRow()
            } else if let state, let failure = state.failure {
                StateView(icon: failure.icon, title: failure.label, message: state.reason == failure.label ? nil : state.reason,
                          tone: failure.tone).plainRow()
            } else if let state, state.loaded {
                if state.bots.isEmpty {
                    StateView(icon: MousseIcons.mouse, title: "No bots",
                              message: state.reason ?? "Bots you share with this phone on \(computerName.isEmpty ? "the computer" : computerName) show up here.")
                        .plainRow()
                }
                Section {
                    ForEach(state.bots, id: \.id) { row in
                        NavigationLink(destination: BotsView(sessions: sessions, computer: computer, computerName: computerName, bot: row)) {
                            HStack(spacing: 12) {
                                LoadedBotFace(owner: computer, row: row, watcher: watcher, happy: happy[row.id] != nil)
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(row.name).font(MousseType.rowTitle).foregroundStyle(MousseColor.text)
                                    if let description = row.description {
                                        Text(description).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary).lineLimit(2)
                                    }
                                    if let line = BotLine(bot: row) {
                                        Text(line.text).font(MousseType.caption).foregroundStyle(line.tone.color).lineLimit(1)
                                    }
                                }
                            }
                            .padding(.vertical, 6)
                            .accessibilityElement(children: .combine)
                        }
                        .listRowBackground(MousseColor.raised)
                        .listRowSeparatorTint(MousseColor.line)
                    }
                }
            } else {
                SkeletonRows(count: 4).plainRow()
            }
        }
        .listStyle(.insetGrouped)
        .mousseList()
        .navigationTitle("Bots")
    }

    private var chat: some View {
        ScrollViewReader { scroll in
            List {
                if fault {
                    StateView(icon: MousseIcons.alert, title: "Couldn’t load bots.", tone: .danger).plainRow()
                } else if let state, let failure = state.failure {
                    StateView(icon: failure.icon, title: failure.label, message: state.reason == failure.label ? nil : state.reason,
                              tone: failure.tone).plainRow()
                } else if let state, state.loaded {
                    if state.messages.isEmpty && outgoing.isEmpty && state.reply == nil && state.activity == nil, let profile = chatProfile {
                        BotHello(row: profile, picture: chatFace).plainRow(top: 48)
                    }
                    ForEach(state.messages, id: \.id) { message in
                        messageRow(message)
                            .plainRow()
                            .onAppear {
                                if !message.sendKeys.isEmpty { sendTrace("host row appeared") }
                            }
                    }
                    if let reply = state.reply {
                        BotReply(profile: chatProfile, picture: chatFace, text: reply, placeholder: nil, streaming: true).plainRow()
                    }
                    if let status = state.activity {
                        BotActivity(status: status).plainRow()
                    }
                } else {
                    HStack { Spacer(); Spinner(size: 22, color: MousseColor.accent); Spacer() }.plainRow(top: 80)
                }
                ForEach(outgoing, id: \.id) { OutgoingMessage(row: $0, ownerTint: true).plainRow(top: 6, bottom: 6) }
                Color.clear.frame(height: 1).id("latest-bot-message").plainRow(top: 0, bottom: 0)
            }
            .listStyle(.plain)
            .environment(\.defaultMinListRowHeight, 1)
            .mousseList()
            .detailPanelSwipe(.opens) { openPanel() }
            .onChange(of: outgoing.last?.id) { id in
                if id != nil { scroll.scrollTo("latest-bot-message", anchor: .bottom) }
            }
            .mousseKeyboardAnchor(enabled: composing) {
                scroll.scrollTo("latest-bot-message", anchor: .bottom)
            }
            .onChange(of: state?.messages.last?.id) { _ in
                scroll.scrollTo("latest-bot-message", anchor: .bottom)
                settleUntil = Date().addingTimeInterval(3)
            }
            .environment(\.markdownParsed, { repliesParsed += 1 })
            .onChange(of: repliesParsed) { _ in
                if Date() < settleUntil { scroll.scrollTo("latest-bot-message", anchor: .bottom) }
            }
            .task(id: state?.messages.last?.id) {
                // Rows measure themselves as they come into view, so the first jump can land short of the end.
                for delay: UInt64 in [200_000_000, 500_000_000] {
                    try? await Task.sleep(nanoseconds: delay)
                    guard !Task.isCancelled, Date() < settleUntil else { return }
                    scroll.scrollTo("latest-bot-message", anchor: .bottom)
                }
            }
            .onChange(of: state?.reply != nil) { shown in
                if shown { scroll.scrollTo("latest-bot-message", anchor: .bottom) }
            }
        }
        .onChange(of: confirmed) { _ in confirmOutgoing() }
        .onChange(of: outbox?.revision) { _ in confirmOutgoing() }
        .task(id: state?.revision) {
            // Replies are parsed off the main thread ahead of drawing, newest first.
            guard let messages = state?.messages else { return }
            await MarkdownCache.warm(messages.reversed().lazy.filter { !$0.owner }.prefix(60).map(\.text))
        }
        .task(id: composer.map(ObjectIdentifier.init)) {
            if let composer {
                await watchOutbox(composer) { outbox = $0 }
            }
        }
        .safeAreaInset(edge: .bottom) {
            if let composer {
                VStack(spacing: 0) {
                    if state?.loaded == true && state?.canSend != true {
                        HStack(spacing: 8) {
                            IconView(icon: MousseIcons.refresh, size: 16, color: MousseColor.warning)
                            Text("Update needed").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                            Spacer()
                        }
                        .padding(.horizontal, 16).padding(.top, 8)
                    }
                    ThreadComposer(composer: composer, working: false,
                                   enabled: state?.canSend == true && !fault,
                                   photoLimit: state?.canAttach == true ? 10 : 0,
                                   onFocusChange: { composing = $0 })
                }
            }
        }
        .navigationTitle(chatProfile?.name ?? bot?.name ?? "Bots")
        .navigationBarTitleDisplayMode(.inline)
        .mousseDetailBar()
        .toolbar {
            ToolbarItem(placement: .principal) {
                if let profile = chatProfile {
                    // The face, name and status line are one big target, as WhatsApp's chat header.
                    Button(action: openPanel) {
                        HStack(spacing: 10) {
                            BotFace(row: profile, picture: chatFace, size: MousseTokens.faceHeader, happy: happy[profile.id] != nil)
                            VStack(alignment: .leading, spacing: 1) {
                                Text(profile.name).font(MousseType.headline).foregroundStyle(MousseColor.text).lineLimit(1)
                                if profile.state != nil, let line = BotLine(bot: profile) {
                                    Text(line.text).font(MousseType.caption).foregroundStyle(line.tone.color).lineLimit(1)
                                }
                            }
                        }
                        .frame(minHeight: 44)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityElement(children: .combine)
                    .accessibilityAddTraits([.isHeader, .isButton])
                    .accessibilityHint("Opens \(profile.name)’s panel")
                }
            }
            ToolbarItem(placement: .navigationBarTrailing) {
                if let profile = chatProfile {
                    IconButton(icon: MousseIcons.info, label: "About \(profile.name)", color: MousseColor.text, action: openPanel)
                }
            }
        }
        .background {
            NavigationLink(isActive: $showingPanel) {
                if let profile = chatProfile {
                    BotPanelView(sessions: sessions, computer: computer, bot: profile, picture: chatFace, section: $section) {
                        watching = true
                        showingPanel = false
                    }
                }
            } label: { EmptyView() }
        }
        .overlay {
            if watching, let profile = chatProfile {
                BrowserMiniPlayer(shown: mini, botName: profile.name) {
                    section = .browser
                    showingPanel = true
                } close: {
                    watching = false
                }
            }
        }
        // One watch at a time: while the panel is open it watches the browser itself, at the full rate.
        .task(id: watching && !showingPanel) {
            guard watching, !showingPanel, let bot else { mini = nil; return }
            await watchBotBrowser(core, sessions, computer: computer, bot: bot.id, watch: .mini) { mini = $0 }
        }
        .opensThreadLinks(sessions: sessions, computer: computer) { link in
            link.node == nil ? state?.live?.threads.first { $0.id == link.thread }?.title : nil
        }
        .onAppear {
            guard !started else { return }
            started = true
            if panelStart == "mini" {
                watching = true
            } else if let start = BotPanelSection(name: panelStart) {
                section = start
                showingPanel = true
                // Over the home this is a second push at launch, which the navigation view undoes while the first still
                // settles (as SettingsView's demo route): open it again once settled.
                Task {
                    for _ in 0..<2 {
                        try? await Task.sleep(nanoseconds: 1_200_000_000)
                        if !showingPanel { showingPanel = true }
                    }
                }
            }
        }
        .task(id: chatProfile.map { BotFace.key(owner: computer, row: $0) + ($0.faceDrawn ? "/drawn" : "") }) {
            guard let profile = chatProfile else { return }
            let picture = await BotFace.load(owner: computer, row: profile, watcher: watcher)
            if !Task.isCancelled { chatFace = picture }
        }
    }
}

/// Desktop's line under a bot's name: what waits on the owner in amber, what it works on in the accent, otherwise Paused
/// or Idle. An older computer sends only the line, which is shown as it is.
private struct BotLine {
    let text: String
    let tone: Tone

    init?(bot: MobileBotRow) {
        switch bot.state {
        case nil:
            guard let status = bot.status else { return nil }
            (text, tone) = (status, .neutral)
        case "paused": (text, tone) = ("Paused", .neutral)
        case "needs_you", "stuck": (text, tone) = (bot.status ?? "Needs you", .warning)
        case "working": (text, tone) = (bot.status ?? "Working…", .accent)
        default: (text, tone) = ("Idle", .neutral)
        }
    }
}

/// A bot's reply: its face in a 28pt gutter and the text without a bubble, as the phone client drew it. Faces beside
/// messages only blink; the header's face carries the bot's state.
private struct BotReply<Extra: View>: View {
    let profile: MobileBotRow?
    let picture: UIImage?
    let text: String
    let placeholder: String?
    var streaming = false
    @ViewBuilder var extra: () -> Extra

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            Group {
                if let profile { BotFace(row: profile, picture: picture, size: MousseTokens.faceMessage, motion: .blink) }
                else { Color.clear }
            }
            .frame(width: MousseTokens.faceMessage, height: MousseTokens.faceMessage)
            VStack(alignment: .leading, spacing: 6) {
                if !text.isEmpty { MarkdownView(text: text, streaming: streaming).textSelection(.enabled) }
                if let placeholder { Placeholder(text: placeholder) }
                extra()
            }
            .padding(.top, 2)
        }
        .padding(.vertical, 6)
    }
}

extension BotReply where Extra == EmptyView {
    init(profile: MobileBotRow?, picture: UIImage?, text: String, placeholder: String?, streaming: Bool = false) {
        self.init(profile: profile, picture: picture, text: text, placeholder: placeholder, streaming: streaming) { EmptyView() }
    }
}

/// The bots' last seen states, kept without redrawing the screen.
private final class BotStates {
    var states: [String: String?] = [:]
}

private struct Placeholder: View {
    let text: String
    var body: some View {
        Text(text).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
            .padding(.horizontal, 12).padding(.vertical, 8)
            .background(MousseColor.sunken, in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
    }
}

private struct BotActivity: View {
    let status: String

    var body: some View {
        HStack(spacing: 8) {
            WorkingDots(color: MousseColor.accentText)
            ShimmerText(text: status, font: MousseType.footnote, color: MousseColor.textSecondary)
        }
        .padding(.leading, MousseTokens.faceMessage + 10)
        .padding(.vertical, 6)
        .accessibilityElement(children: .combine)
    }
}

/// An empty chat: the bot's whole face, its name and what it is for.
private struct BotHello: View {
    let row: MobileBotRow
    let picture: UIImage?

    var body: some View {
        VStack(spacing: 0) {
            BotFace(row: row, picture: picture, size: MousseTokens.faceHero, label: row.name)
            Text(row.name).font(MousseType.title).foregroundStyle(MousseColor.text).padding(.top, 16)
            if let description = row.description {
                Text(description).font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
                    .multilineTextAlignment(.center).padding(.top, 6)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, 32)
    }
}
