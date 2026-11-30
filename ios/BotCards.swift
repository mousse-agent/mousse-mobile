import SwiftUI

/// A bot's ask, question or held action. Every choice looks the same: nothing is
/// pre-selected or styled as the one to pick. The core sends an answer at most once.
struct BotCardView: View {
    let card: MobileBotCard
    let answer: (String) async -> MobileActionFailure?
    @State private var busy = false
    @State private var failure: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if !card.title.isEmpty {
                Text(card.title).font(.subheadline.weight(.semibold)).textSelection(.enabled)
            }
            ForEach(Array(card.lines.enumerated()), id: \.offset) { _, line in
                Text(line).font(.subheadline).foregroundStyle(.secondary)
            }
            if let content = card.content {
                ScrollView(.horizontal) {
                    Text(content).font(.system(.caption, design: .monospaced)).textSelection(.enabled)
                }
                .accessibilityLabel("Everything it will send")
            }
            if let settled = card.settled {
                Text(settled).font(.subheadline).foregroundStyle(.secondary)
            }
            if let blocked = card.blocked {
                Text(blocked).font(.subheadline).foregroundStyle(.secondary)
            }
            ForEach(card.choices, id: \.id) { choice in
                Button {
                    guard !busy else { return }
                    busy = true
                    failure = nil
                    Task { @MainActor in
                        failure = await answer(choice.id)?.reason
                        busy = false
                    }
                } label: {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(choice.label)
                        if let detail = choice.detail { Text(detail).font(.caption).foregroundStyle(.secondary) }
                    }
                }
                .buttonStyle(.bordered)
                .disabled(busy || choice.unavailable != nil)
                if let unavailable = choice.unavailable {
                    Text(unavailable).font(.caption).foregroundStyle(.secondary)
                }
            }
            if card.other && !card.choices.isEmpty {
                Text("Or answer in the chat.").font(.caption).foregroundStyle(.secondary)
            }
            if let failure { Text(failure).font(.subheadline).foregroundStyle(.secondary) }
        }
        .padding(MousseTokens.inset)
        .background(MousseTokens.raised, in: RoundedRectangle(cornerRadius: MousseTokens.cardRadius))
    }
}
