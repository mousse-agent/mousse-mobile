import SwiftUI

/// A message's cards (a bot's `show_card`, and Mousse's own), drawn natively from their data in order. A revised card
/// arrives as the same message again, so these redraw from the newest copy.
struct MessageCards: View {
    let cards: [MobileShowCard]
    let reader: MediaReader?
    let message: String

    var body: some View {
        if !cards.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                ForEach(Array(cards.enumerated()), id: \.offset) { _, card in
                    ShowCardView(card: card, reader: reader, message: message)
                }
            }
        }
    }
}

private struct ShowCardView: View {
    let card: MobileShowCard
    let reader: MediaReader?
    let message: String

    var body: some View {
        switch card {
        case let .facts(title, rows):
            FactsCard(title: title, rows: rows.map { (label: $0.label, value: $0.value) })
        case let .checklist(title, items):
            ChecklistCard(title: title, rows: items.map { ChecklistRow(text: $0.text, mark: $0.state.mark) })
        case let .progress(label, done, total, note):
            ProgressCard(label: label, done: done, total: total, note: note)
        case let .gallery(title, pictures):
            ShowCardPanel(title: title) {
                if let reader { MessageMedia(items: pictures, reader: reader, message: message) }
            }
            .accessibilityElement(children: .contain)
            .accessibilityLabel(title ?? "Pictures")
        case let .notice(kind, title, lines, footnote):
            NoticeCard(icon: kind.icon, title: title, lines: lines, footnote: footnote)
        }
    }
}

private extension MobileChecklistState {
    var mark: ChecklistMark {
        switch self {
        case .done: .done
        case .doing: .doing
        case .todo: .todo
        case .skipped: .skipped
        }
    }
}

private extension MobileNoticeKind {
    var icon: MousseIcon {
        switch self {
        case .automation: MousseIcons.recent
        case .watcher: MousseIcons.waiting
        case .offer: MousseIcons.send
        case .sandbox: MousseIcons.shield
        }
    }
}
