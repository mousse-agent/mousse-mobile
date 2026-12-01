import MousseUI
import SwiftUI

/// A notice from Mousse the core read off a thread row (`notice.rs`), as the UI library's quiet `SystemRow`.
struct NoticeRow: View {
    let notice: MobileNotice

    var body: some View {
        SystemRow(lines: notice.lines.map { line in
            SystemLine(icon: noticeIcon(line.icon), name: line.name, detail: line.detail, tone: line.tone.system,
                       words: line.words.map { SystemWords(text: $0.text, mono: $0.mono) })
        }, more: Int(notice.more))
    }
}

/// The bubble of a message sent in a thread: the person's own, or, when another agent or a bot wrote it, a neutral one
/// that names its sender, as desktop does.
struct SentBubble<Content: View>: View {
    let sender: MobileSender?
    @ViewBuilder let content: () -> Content

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let sender { SenderLabel(name: sender.name, thread: sender.thread) }
            content()
        }
        .padding(.horizontal, 14).padding(.vertical, 10)
        .background(sender == nil ? MousseColor.bubble : MousseColor.text.opacity(0.06),
                    in: RoundedRectangle(cornerRadius: MousseTokens.radiusBubble, style: .continuous))
    }
}

func noticeIcon(_ key: String) -> MousseIcon {
    switch key {
    case "terminal": MousseIcons.terminal
    case "agent": MousseIcons.sparkle
    case "note": MousseIcons.chat
    case "wake": MousseIcons.recent
    case "thread": MousseIcons.link
    case "question": MousseIcons.question
    default: MousseIcons.info
    }
}

private extension MobileNoticeTone {
    var system: SystemTone {
        switch self {
        case .done: .done
        case .failed: .failed
        case .stopped: .stopped
        case .asking: .asking
        case .waiting: .waiting
        }
    }
}
