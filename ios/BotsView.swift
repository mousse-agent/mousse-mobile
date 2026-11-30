import SwiftUI

struct BotsView: View {
    let sessions: MobileSessions
    let computer: String
    var bot: MobileBotRow? = nil
    @State private var state: MobileBotView?
    @State private var watcher: MobileBots?
    @State private var fault = false
    @State private var composer: MobileComposer?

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
                            if let profile = state.bots.first { identity(profile) }
                            ForEach(state.messages, id: \.id) { message in
                                VStack(alignment: .leading, spacing: 4) {
                                    HStack(spacing: MousseStyle.gap) {
                                        if !message.owner, let profile = state.bots.first {
                                            BotFace(owner: computer, row: profile, watcher: watcher)
                                        }
                                        Text(message.owner ? "You" : state.bots.first?.name ?? bot?.name ?? "Bot")
                                            .font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                                    }
                                    if !message.text.isEmpty { Text(message.text) }
                                    if let placeholder = message.placeholder {
                                        Text(placeholder).font(.subheadline).foregroundStyle(.secondary)
                                            .padding(MousseStyle.gap)
                                            .background(MousseStyle.raised, in: RoundedRectangle(cornerRadius: MousseStyle.cardRadius))
                                    }
                                }
                                .padding(MousseStyle.gap)
                                .background(message.owner ? MousseStyle.bubble : Color.clear,
                                            in: RoundedRectangle(cornerRadius: MousseStyle.bubbleRadius))
                                .listRowBackground(MousseStyle.canvas)
                                .listRowSeparator(.hidden)
                            }
                            if let status = state.activity {
                                Label(status, systemImage: "ellipsis").foregroundStyle(.secondary)
                            }
                            if let reply = state.reply { Text(reply) }
                            Color.clear.frame(height: 1).id("latest-bot-message").accessibilityHidden(true)
                        } else {
                            if state.bots.isEmpty {
                                Text(state.reason ?? "No bots").foregroundStyle(.secondary)
                            }
                            ForEach(state.bots, id: \.id) { row in
                                NavigationLink(destination: BotsView(sessions: sessions, computer: computer, bot: row)) {
                                    identity(row)
                                }
                            }
                        }
                    } else {
                        ProgressView(bot == nil ? "Loading bots…" : "Loading chat…")
                    }
                } else {
                    ProgressView()
                }
            }
            .mousseList()
            .onChange(of: state?.messages.last?.id) { _ in
                if bot != nil { scroll.scrollTo("latest-bot-message", anchor: .bottom) }
            }
            .onChange(of: state?.reply != nil) { shown in
                if shown { scroll.scrollTo("latest-bot-message", anchor: .bottom) }
            }
        }
        .safeAreaInset(edge: .bottom) {
            if let composer {
                ThreadComposer(composer: composer, working: false,
                               enabled: state?.canSend == true && !fault,
                               photoLimit: state?.canAttach == true ? 10 : 0)
                if state?.loaded == true && state?.canSend != true {
                    Text("Update needed").font(.caption).foregroundStyle(.secondary)
                }
            }
        }
        .navigationTitle(bot?.name ?? "Bots")
        .task {
            if let bot {
                composer = MobileComposer.forBot(sessions: sessions, computer: computer, bot: bot.id)
            }
            do {
                let watcher = try MobileBots(sessions: sessions, computer: computer, bot: bot?.id)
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
    private func identity(_ row: MobileBotRow) -> some View {
        HStack(spacing: MousseStyle.gap) {
            BotFace(owner: computer, row: row, watcher: watcher)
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

/// A small native face derived from the desktop's display-safe look.
private struct BotFace: View {
    let owner: String
    let row: MobileBotRow
    let watcher: MobileBots?
    @State private var picture: UIImage?

    private var colour: UInt32 { row.colour }

    private var key: String {
        ["botFace", owner, row.id, row.appearance].map { "\($0.utf8.count):\($0)" }.joined()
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
                fallback
            }
        }
        .frame(width: 28, height: 28)
        .accessibilityHidden(true)
        .task(id: watcher == nil ? nil : key) {
            picture = threadPictures.object(forKey: key as NSString)
            guard picture == nil, let bytes = await watcher?.face(bot: row.id), !Task.isCancelled else { return }
            picture = cachePicture(bytes, key: key)
        }
    }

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
