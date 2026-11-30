import SwiftUI

/// A bot's ask, question or held action, on the same lit card as a thread's questions. Every choice is the same neutral
/// button in the order the bot sent them: nothing is pre-selected or styled as the one to pick. The core sends an answer
/// at most once.
struct BotCardView: View {
    let card: MobileBotCard
    let answer: (String) async -> MobileActionFailure?
    @State private var busy = false
    @State private var failure: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if !card.title.isEmpty {
                Text(card.title).font(MousseType.bodyStrong).foregroundStyle(MousseColor.text).textSelection(.enabled)
            }
            ForEach(Array(card.lines.enumerated()), id: \.offset) { _, line in
                Text(line).font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
            }
            if let content = card.content {
                ScrollView(.horizontal, showsIndicators: false) {
                    Text(content).font(MousseType.codeSmall).foregroundStyle(MousseColor.text)
                        .fixedSize()
                        .textSelection(.enabled)
                        .padding(12)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(MousseColor.sunken, in: RoundedRectangle(cornerRadius: MousseTokens.radiusCode, style: .continuous))
                .accessibilityLabel("Everything it will send")
            }
            if let settled = card.settled {
                Text(settled).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
            }
            if let blocked = card.blocked {
                Text(blocked).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
            }
            if !card.choices.isEmpty {
                VStack(alignment: .leading, spacing: MousseTokens.space2) {
                    ForEach(card.choices, id: \.id) { choice in
                        let enabled = !busy && choice.unavailable == nil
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
                                Text(choice.label).font(MousseType.subhead).foregroundStyle(MousseColor.text)
                                if let detail = choice.detail {
                                    Text(detail).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                                }
                            }
                            .multilineTextAlignment(.leading)
                            .frame(maxWidth: .infinity, minHeight: MousseTokens.touch - 22, alignment: .leading)
                            .padding(.horizontal, 14).padding(.vertical, 11)
                            .background(MousseColor.pressed, in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
                            .opacity(enabled ? 1 : 0.45)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .disabled(!enabled)
                        if let unavailable = choice.unavailable {
                            Text(unavailable).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary).padding(.leading, 4)
                        }
                    }
                }
            }
            if card.other && !card.choices.isEmpty {
                Text("Or answer in the chat.").font(MousseType.footnote).foregroundStyle(MousseColor.textMuted)
            }
            if let failure {
                Text(failure).font(MousseType.footnote).foregroundStyle(MousseColor.danger)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .litCard()
        .padding(.vertical, 4)
    }
}
