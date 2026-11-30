import SwiftUI
import ImageIO

struct BotsView: View {
    let sessions: MobileSessions
    let computer: String
    var bot: MobileBotRow? = nil
    @Environment(\.coreObjects) private var core
    @State private var state: MobileBotView?
    @State private var watcher: MobileBots?
    @State private var fault = false
    @State private var composer: MobileComposer?
    @State private var composing = false
    @State private var chatFace: UIImage?
    @State private var outbox: MobileOutbox?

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

    var body: some View {
        ScrollViewReader { scroll in
            List {
                if fault {
                    Text("Couldn’t load bots.").foregroundStyle(.secondary)
                } else if let state {
                    if let failure = state.failure {
                        Text(state.reason ?? failure.label).foregroundStyle(.secondary)
                    } else if state.loaded {
                        if bot != nil {
                            if let profile = state.bots.first {
                                identity(profile, face: BotFace(row: profile, picture: chatFace))
                            }
                            ForEach(state.messages, id: \.id) { message in
                                VStack(alignment: .leading, spacing: 4) {
                                    HStack(spacing: MousseTokens.gap) {
                                        if !message.owner, let profile = state.bots.first {
                                            BotFace(row: profile, picture: chatFace)
                                        }
                                        Text(message.owner ? "You" : state.bots.first?.name ?? bot?.name ?? "Bot")
                                            .font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                                    }
                                    if !message.text.isEmpty {
                                        Text(message.text).textSelection(.enabled)
                                        CopyButton(text: message.text)
                                    }
                                    if let card = message.card, let watcher {
                                        BotCardView(card: card) { await watcher.answer(card: card.id, choice: $0) }
                                    }
                                    if let placeholder = message.placeholder {
                                        Text(placeholder).font(.subheadline).foregroundStyle(.secondary)
                                            .padding(MousseTokens.gap)
                                            .background(MousseTokens.raised, in: RoundedRectangle(cornerRadius: MousseTokens.cardRadius))
                                    }
                                }
                                .padding(MousseTokens.gap)
                                .background(message.owner ? MousseTokens.bubble : Color.clear,
                                            in: RoundedRectangle(cornerRadius: MousseTokens.bubbleRadius))
                                .listRowBackground(MousseTokens.canvas)
                                .listRowSeparator(.hidden)
                                .onAppear {
                                    if !message.sendKeys.isEmpty { sendTrace("host row appeared") }
                                }
                            }
                            if let status = state.activity {
                                BotActivity(status: status)
                            }
                            if let reply = state.reply { Text(reply) }
                        } else {
                            if state.bots.isEmpty {
                                Text(state.reason ?? "No bots").foregroundStyle(.secondary)
                            }
                            ForEach(state.bots, id: \.id) { row in
                                NavigationLink(destination: BotsView(sessions: sessions, computer: computer, bot: row)) {
                                    identity(row, face: BotListFace(owner: computer, row: row, watcher: watcher))
                                }
                            }
                        }
                    } else {
                        ProgressView(bot == nil ? "Loading bots…" : "Loading chat…")
                    }
                } else {
                    ProgressView()
                }
                if bot != nil {
                    ForEach(outgoing, id: \.id) { OutgoingMessage(row: $0) }
                    Color.clear.frame(height: 1).id("latest-bot-message").accessibilityHidden(true)
                }
            }
            .onChange(of: outgoing.last?.id) { id in
                if id != nil && bot != nil { scroll.scrollTo("latest-bot-message", anchor: .bottom) }
            }
            .mousseList()
            .mousseKeyboardAnchor(enabled: composing) {
                scroll.scrollTo("latest-bot-message", anchor: .bottom)
            }
            .onChange(of: state?.messages.last?.id) { _ in
                if bot != nil { scroll.scrollTo("latest-bot-message", anchor: .bottom) }
            }
            .onChange(of: state?.reply != nil) { shown in
                if shown { scroll.scrollTo("latest-bot-message", anchor: .bottom) }
            }
        }
        .onChange(of: confirmed) { _ in confirmOutgoing() }
        .onChange(of: outbox?.revision) { _ in confirmOutgoing() }
        .task(id: composer.map(ObjectIdentifier.init)) {
            if let composer {
                await watchOutbox(composer) { outbox = $0 }
            }
        }
        .safeAreaInset(edge: .bottom) {
            if let composer {
                ThreadComposer(composer: composer, working: false,
                               enabled: state?.canSend == true && !fault,
                               photoLimit: state?.canAttach == true ? 10 : 0,
                               onFocusChange: { composing = $0 })
                if state?.loaded == true && state?.canSend != true {
                    Text("Update needed").font(.caption).foregroundStyle(.secondary)
                }
            }
        }
        .navigationTitle(chatProfile?.name ?? bot?.name ?? "Bots")
        .navigationBarTitleDisplayMode(bot == nil ? .automatic : .inline)
        .toolbar {
            ToolbarItem(placement: .principal) {
                if let profile = chatProfile {
                    HStack(spacing: MousseTokens.gap) {
                        BotFace(row: profile, picture: chatFace)
                        Text(profile.name).font(.headline).lineLimit(1)
                    }
                    .accessibilityAddTraits(.isHeader)
                }
            }
        }
        .task(id: chatProfile.map { BotFace.key(owner: computer, row: $0) }) {
            guard let profile = chatProfile else { return }
            let picture = await BotFace.load(owner: computer, row: profile, watcher: watcher)
            if !Task.isCancelled { chatFace = picture }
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
    }
    private func identity(_ row: MobileBotRow, face: some View) -> some View {
        HStack(spacing: MousseTokens.gap) {
            face
            VStack(alignment: .leading, spacing: 4) {
                Text(row.name).font(.headline)
                if let description = row.description {
                    Text(description).font(.subheadline).lineLimit(2)
                }
                if let status = row.status {
                    Text(status).font(.caption).foregroundStyle(.secondary)
                }
            }
        }
    }
}

private struct BotActivity: View {
    let status: String
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        HStack(spacing: MousseTokens.gap) {
            TimelineView(.animation(minimumInterval: 1.0 / 12, paused: reduceMotion)) { context in
                let phase = context.date.timeIntervalSinceReferenceDate * 5
                Image(systemName: "ellipsis")
                    .foregroundStyle(MousseTokens.accent)
                    .opacity(reduceMotion ? 1 : 0.7 + 0.3 * sin(phase))
                    .accessibilityHidden(true)
            }
            Text(status).foregroundStyle(.secondary)
        }
        .font(.caption)
    }
}

private struct BotListFace: View {
    let owner: String
    let row: MobileBotRow
    let watcher: MobileBots?
    @State private var picture: UIImage?

    var body: some View {
        BotFace(row: row, picture: picture)
            .task(id: watcher == nil ? nil : BotFace.key(owner: owner, row: row)) {
                picture = await BotFace.load(owner: owner, row: row, watcher: watcher)
            }
    }
}

/// A small native face derived from the desktop's display-safe look.
private struct BotFace: View {
    let row: MobileBotRow
    let picture: UIImage?

    private var colour: UInt32 { row.colour }

    static func key(owner: String, row: MobileBotRow) -> String {
        ["botFace", owner, row.id, row.appearance].map { "\($0.utf8.count):\($0)" }.joined()
    }

    static func load(owner: String, row: MobileBotRow, watcher: MobileBots?) async -> UIImage? {
        let key = key(owner: owner, row: row)
        if let cached = threadPictures.object(forKey: key as NSString) { return cached }
        guard let bytes = await watcher?.face(bot: row.id), !Task.isCancelled else { return nil }
        return cachePicture(bytes, key: key)
    }

    private var tint: Color {
        Color(red: Double((colour >> 16) & 255) / 255,
              green: Double((colour >> 8) & 255) / 255,
              blue: Double(colour & 255) / 255)
    }

    var body: some View {
        Group {
            if let picture {
                Image(uiImage: picture).resizable().scaledToFit()
            } else {
                ZStack {
                    let pictures = row.faceLayers.compactMap(Self.layer)
                    if pictures.count == row.faceLayers.count && !pictures.isEmpty {
                        ForEach(Array(pictures.enumerated()), id: \.offset) { _, image in
                            Image(uiImage: image).resizable().scaledToFit()
                        }
                    } else {
                        fallback
                    }
                }
            }
        }
        .frame(width: 28, height: 28)
        .accessibilityHidden(true)
    }

    private static func layer(_ name: String) -> UIImage? {
        let key = name as NSString
        if let cached = layerCache.object(forKey: key) { return cached }
        guard let url = Bundle.main.resourceURL?.appendingPathComponent("bot-faces").appendingPathComponent(name),
              let source = CGImageSourceCreateWithURL(url as CFURL, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else { return nil }
        let picture = UIImage(cgImage: image)
        layerCache.setObject(picture, forKey: key, cost: image.bytesPerRow * image.height)
        return picture
    }

    private static let layerCache: NSCache<NSString, UIImage> = {
        let cache = NSCache<NSString, UIImage>()
        cache.totalCostLimit = 8 * 1024 * 1024
        return cache
    }()

    private var fallback: some View {
        ZStack {
            HStack(spacing: 10) {
                Circle().frame(width: 8, height: 8)
                Circle().frame(width: 8, height: 8)
            }
            .foregroundStyle(tint)
            .offset(y: -7)
            Ellipse().fill(tint).frame(width: 23, height: 18).offset(y: 1)
            HStack(spacing: 5) {
                Capsule().frame(width: 2.5, height: 4)
                Capsule().frame(width: 2.5, height: 4)
            }
            .foregroundStyle(.black)
        }
    }
}
