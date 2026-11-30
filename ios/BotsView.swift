import SwiftUI

struct BotsView: View {
    let sessions: MobileSessions
    let computer: String
    var bot: MobileBotRow? = nil
    @State private var state: MobileBotView?
    @State private var watcher: MobileBots?
    @State private var fault = false

    var body: some View {
        List {
            if fault {
                Text("Couldn’t load bots.").foregroundStyle(.secondary)
            } else if let state {
                if let failure = state.failure {
                    Text(state.reason ?? failure.label).foregroundStyle(.secondary)
                } else if state.loaded {
                    if bot != nil {
                        ForEach(state.messages, id: \.id) { message in
                            VStack(alignment: .leading, spacing: 4) {
                                Text(message.owner ? "You" : bot?.name ?? "Bot")
                                    .font(.caption).foregroundStyle(.secondary)
                                if !message.text.isEmpty { Text(message.text) }
                                if let placeholder = message.placeholder {
                                    Text(placeholder).font(.subheadline).foregroundStyle(.secondary)
                                }
                            }
                        }
                        if let reply = state.reply { Text(reply) }
                    } else {
                        if state.bots.isEmpty {
                            Text(state.reason ?? "No bots").foregroundStyle(.secondary)
                        }
                        ForEach(state.bots, id: \.id) { row in
                            NavigationLink(destination: BotsView(sessions: sessions, computer: computer, bot: row)) {
                                Label {
                                    Text(row.name)
                                } icon: {
                                    BotFace(colour: row.colour)
                                }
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
        .navigationTitle(bot?.name ?? "Bots")
        .task {
            do {
                let watcher = try MobileBots(sessions: sessions, computer: computer, bot: bot?.id)
                self.watcher = watcher
                defer { watcher.stop() }
                var next = watcher.current()
                while !Task.isCancelled {
                    state = next
                    next = await watcher.next(after: next.revision)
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
}

/// A small native face derived from the desktop's display-safe look.
private struct BotFace: View {
    let colour: UInt32

    private var tint: Color {
        Color(red: Double((colour >> 16) & 255) / 255,
              green: Double((colour >> 8) & 255) / 255,
              blue: Double(colour & 255) / 255)
    }

    var body: some View {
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
        .frame(width: 28, height: 28)
        .accessibilityHidden(true)
    }
}
