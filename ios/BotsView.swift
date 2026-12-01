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
    @State private var pictures: MediaReader?
    @State private var applets: MobileApplets?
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
    /// `@` tags the owner's other bots: the chat's own view holds only this bot, so the computer's list is read once the
    /// first `@` is typed, and kept while the chat is open.
    @StateObject private var mentionFeed = BotMentionFeed()
    @Environment(\.botPanelStart) private var panelStart
    /// Message actions (ChatMessageActions.swift): the selection, the phone's voice, the reply being written and the
    /// message a reply's quote just went to.
    @StateObject private var selection = MessageSelection()
    @StateObject private var voice = ReadAloud()
    @State private var replying: ReplyDraft?
    @State private var flash: String?
    @Environment(\.messageActionsStart) private var actionsStart
    /// Reactions (desktop's `bots.chat.react`): every bot emoji open instead of the quick six, and why one wasn't set.
    @State private var allReactions = false
    @State private var reactionFailure: MobileActionFailure?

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

    /// The bot's name in a reply's words.
    private var botName: String { chatProfile?.name ?? bot?.name ?? "the bot" }

    /// A whole-message reply names the message it answers (desktop's `replyTo`), shown by its first line.
    private func replyTo(_ message: MobileBotMessage) -> ReplyDraft {
        let line = quoteLine(text: message.text)
        return ReplyDraft(title: message.owner ? "Replying to your message" : "Replying to \(botName)’s message",
                          snippet: line.isEmpty ? "Files" : line, messageId: message.id)
    }

    /// The selected messages in the chat's order.
    private var picked: [ActionMessage] {
        (state?.messages ?? []).filter { selection.ids.contains($0.id) }.map { ActionMessage(id: $0.id, text: $0.text) }
    }

    /// Sets `emoji` on a bot message, or takes its reaction off with nil. The core shows it at once, dimmed until the
    /// computer has it, and keeps it on the phone while the computer can't be reached.
    private func react(_ message: MobileBotMessage, _ emoji: String?) {
        guard let watcher else { return }
        Task { @MainActor in
            if let failure = await watcher.react(message: message.id, emoji: emoji) { reactionFailure = failure }
        }
    }

    /// One bot message selected: its quick reactions just above it, the owner's own lit; "+" opens every bot emoji.
    @ViewBuilder private func reactionPicker(_ message: MobileBotMessage) -> some View {
        if state?.canReact == true, !message.owner, selection.ids == [message.id] {
            let mine: Set<String> = message.reaction.map { [$0] } ?? []
            let pick = { (emoji: String) -> Void in
                selection.clear()
                allReactions = false
                react(message, reactionToggled(current: message.reaction, picked: emoji))
            }
            Group {
                if allReactions {
                    ReactionGrid(emoji: botReactionEmoji(), mine: mine, onPick: pick)
                } else {
                    QuickReactions(emoji: botQuickReactions(), mine: mine, onMore: { allReactions = true }, onPick: pick)
                }
            }
            .padding(.top, 8)
        }
    }

    /// A reply's quote goes to the message it answers, when that is loaded.
    private func show(_ id: String, scroll: ScrollViewProxy) {
        guard state?.messages.contains(where: { $0.id == id }) == true else { return }
        withAnimation { scroll.scrollTo(id, anchor: .center) }
        flash = id
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 1_200_000_000)
            if flash == id { flash = nil }
        }
    }

    /// Your message in your tinted bubble, or the bot's reply across the chat; each with any card under it. Messages in a
    /// row from one side (`grouped`) sit close together. A long press selects it and a swipe to the right replies to it;
    /// a reply shows what it answers unless that is the message right above it, as on desktop. A selected bot message's
    /// quick reactions sit just above it, outside the message's own taps, which would otherwise unselect it.
    @ViewBuilder private func messageRow(_ message: MobileBotMessage, grouped: Bool, above: String?,
                                         jump: @escaping (String) -> Void) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            reactionPicker(message)
            SwipeToReply(enabled: state?.canSend == true && !selection.showing, onReply: { replying = replyTo(message) }) {
                messageBody(message, grouped: grouped, above: above, jump: jump)
            }
            .selectableMessage(selected: selection.ids.contains(message.id), selecting: selection.active,
                               enabled: !message.text.isEmpty && selection.textOf != message.id) { selection.toggle(message.id) }
        }
    }

    @ViewBuilder private func messageBody(_ message: MobileBotMessage, grouped: Bool, above: String?,
                                          jump: @escaping (String) -> Void) -> some View {
        let picking = selection.textOf == message.id
        let quote = { (words: String) in
            replying = quoteReply(title: replyTo(message).title, picked: words)
            selection.textOf = nil
        }
        let quoted = message.replyTo.flatMap { $0.id == above ? nil : $0 }
        if message.owner {
            VStack(alignment: .trailing, spacing: 6) {
                if let quoted { replyQuote(quoted, jump: jump).padding(.leading, 48) }
                if !message.text.isEmpty {
                    Group {
                        if picking {
                            SelectableText(selectableWords(parts: [MobileTextPart(quote: false, text: plainBotTags(text: message.text))]), onQuote: quote)
                        } else {
                            Text(plainBotTags(text: message.text)).font(MousseType.body).foregroundStyle(MousseColor.text)
                        }
                    }
                    .padding(.horizontal, 14).padding(.vertical, 10)
                    .background(MousseColor.ownerBubble, in: BubbleShape(owner: true))
                    .padding(.leading, 48)
                }
                if let pictures { MessageMedia(items: message.media, reader: pictures, message: message.id).padding(.top, 6) }
                if let placeholder = message.placeholder { Placeholder(text: placeholder) }
                card(message)
            }
            .frame(maxWidth: .infinity, alignment: .trailing)
            .padding(.top, messageGap(grouped: grouped))
        } else {
            BotReply(text: message.text, placeholder: message.placeholder, grouped: grouped, picking: picking, onQuote: quote) {
                if let quoted { replyQuote(quoted, jump: jump) }
            } extra: {
                if let pictures { MessageMedia(items: message.media, reader: pictures, message: message.id) }
                card(message)
                MessageLinkRows(text: message.text, describe: describe)
                if let reaction = message.reaction {
                    // The owner's reaction, dimmed while it is on its way; a tap takes it off.
                    ReactionChips(chips: [ReactionChipItem(emoji: reaction, count: 1, mine: true, pending: message.reactionPending)],
                                  enabled: state?.canReact == true && !selection.active) { _ in react(message, nil) }
                }
            }
        }
    }

    private func replyQuote(_ quoted: MobileBotQuote, jump: @escaping (String) -> Void) -> some View {
        ReplyQuote(title: quoted.owner ? nil : botName,
                   snippet: quoted.gone ? "This message was removed." : quoted.text.isEmpty ? "Files" : quoted.text,
                   onClick: quoted.gone ? nil : { jump(quoted.id) })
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
        MessageCards(cards: message.cards, reader: pictures, message: message.id)
        MessageApplets(applets: message.applets, host: applets, message: message.id)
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
                pictures = .bot(core.botMedia(sessions, computer: computer, bot: bot.id), computer: computer, bot: bot.id)
                applets = core.botApplets(sessions, computer: computer, bot: bot.id)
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
        .task(id: mentionFeed.wanted) {
            guard mentionFeed.wanted, let bot else { return }
            do {
                let list = try core.bots(sessions, computer: computer, bot: nil)
                defer { list.stop() }
                await withTaskCancellationHandler {
                    var next = list.current()
                    while !Task.isCancelled {
                        if next.loaded || !next.bots.isEmpty {
                            mentionFeed.rows = next.bots.filter { $0.id != bot.id }
                        } else if next.failure != nil {
                            mentionFeed.rows = []
                        }
                        next = await list.next(after: next.revision)
                    }
                } onCancel: {
                    list.stop()
                }
            } catch {
                mentionFeed.rows = []
            }
        }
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
                    let messages = state.messages
                    ForEach(Array(messages.enumerated()), id: \.element.id) { index, message in
                        messageRow(message, grouped: index > 0 && messages[index - 1].owner == message.owner,
                                   above: index > 0 ? messages[index - 1].id : nil) { show($0, scroll: scroll) }
                            .plainRow(top: 0, bottom: 0,
                                      background: selection.ids.contains(message.id) || flash == message.id ? MousseColor.accentTint : .clear)
                            .onAppear {
                                if !message.sendKeys.isEmpty { sendTrace("host row appeared") }
                            }
                    }
                    if let reply = state.reply {
                        BotReply(text: reply, placeholder: nil, streaming: true, grouped: state.messages.last?.owner == false).plainRow(top: 0, bottom: 0)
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
                    ReadAloudBar(voice: voice)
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
                                   onFocusChange: { composing = $0 },
                                   placeholder: "Message " + (chatProfile?.name ?? bot?.name ?? "bot"),
                                   // As desktop's bot chat: `@` tags the owner's other bots on this computer.
                                   mentionBots: mentionFeed,
                                   reply: replying, onReplyDone: { replying = nil })
                }
            }
        }
        // While messages are selected, their bar takes the top bar's place; Close clears the selection.
        .safeAreaInset(edge: .top) {
            if selection.showing {
                MessageSelectionBar(selection: selection, picked: picked, voice: voice, titleOf: { quoteLine(text: $0.text) }) { message in
                    if let found = state?.messages.first(where: { $0.id == message.id }) { replying = replyTo(found) }
                }
            }
        }
        .task(id: actionsStart == nil ? nil : state?.messages.last(where: { !$0.text.isEmpty })?.id) {
            guard let messages = state?.messages else { return }
            let newest = messages.filter { !$0.text.isEmpty }.reversed().map { ActionMessage(id: $0.id, text: $0.text) }
            let reactable = messages.last { !$0.owner && !$0.text.isEmpty }.map { ActionMessage(id: $0.id, text: $0.text) }
            startMessageActions(actionsStart, newest: newest, selection: selection, voice: voice, reactable: reactable) { message, words in
                guard let found = messages.first(where: { $0.id == message.id }) else { return }
                replying = words.map { quoteReply(title: replyTo(found).title, picked: $0) } ?? replyTo(found)
            }
        }
        // The grid of every bot emoji closes with the selection.
        .onChange(of: selection.ids) { _ in allReactions = false }
        // A reaction sent after the chat came back that the computer refused; the next reaction clears it.
        .onChange(of: state?.reactionFailure?.reason) { _ in
            if let failure = state?.reactionFailure { reactionFailure = failure }
        }
        .alert("Couldn’t react", isPresented: Binding(get: { reactionFailure != nil }, set: { if !$0 { reactionFailure = nil } }),
               presenting: reactionFailure) { _ in
            Button("OK", role: .cancel) {}
        } message: { failure in
            Text(failure.reason)
        }
        .navigationTitle(chatProfile?.name ?? bot?.name ?? "Bots")
        .navigationBarTitleDisplayMode(.inline)
        .navigationBarHidden(selection.showing)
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
        .opensThreadLinks(sessions: sessions, computer: computer)
        .onAppear {
            guard !started else { return }
            started = true
            if panelStart == "mini" {
                watching = true
            } else if let start = BotPanelSection(name: panelStart) {
                section = start
                showingPanel = true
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

/// A bot's reply: the text without a bubble, across the chat's width. A chat with one bot shows its face once, in the
/// header, as one-to-one chats do; it isn't repeated beside each message. A reply's quote sits above it; while
/// `picking`, its words are open for Select text.
private struct BotReply<Quote: View, Extra: View>: View {
    let text: String
    let placeholder: String?
    var streaming = false
    var grouped = false
    var picking = false
    var onQuote: (String) -> Void = { _ in }
    @ViewBuilder var quote: () -> Quote
    @ViewBuilder var extra: () -> Extra

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            quote()
            if !text.isEmpty {
                if picking {
                    SelectableText(selectableWords(markdown: text), onQuote: onQuote)
                } else {
                    MarkdownView(text: text, streaming: streaming)
                }
            }
            if let placeholder { Placeholder(text: placeholder) }
            extra()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.top, messageGap(grouped: grouped))
    }
}

extension BotReply where Quote == EmptyView, Extra == EmptyView {
    init(text: String, placeholder: String?, streaming: Bool = false, grouped: Bool = false) {
        self.init(text: text, placeholder: placeholder, streaming: streaming, grouped: grouped, quote: { EmptyView() }) { EmptyView() }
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
        .padding(.top, 10).padding(.bottom, 6)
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
