import SwiftUI

// The cards a bot shows with a message (desktop's BotCards.tsx): drawn from their words and numbers only, never from
// HTML, style or script. Each is a soft panel like desktop's `.bot-card`, with the phone's type and colours.

/// Where a checklist item is.
public enum ChecklistMark: Sendable { case done, doing, todo, skipped }

/// One checklist line.
public struct ChecklistRow: Hashable, Sendable {
    public let text: String
    public let mark: ChecklistMark
    public init(text: String, mark: ChecklistMark) {
        self.text = text
        self.mark = mark
    }
}

/// A card's soft panel and optional title; `content` goes under the title.
public struct ShowCardPanel<Content: View>: View {
    let title: String?
    let content: Content

    public init(title: String? = nil, @ViewBuilder content: () -> Content) {
        self.title = title
        self.content = content()
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let title {
                Text(title).font(MousseType.subhead.weight(.semibold)).foregroundStyle(MousseColor.text)
            }
            content
        }
        .padding(.horizontal, MousseTokens.space3)
        .padding(.vertical, 10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(MousseColor.text.opacity(0.05), in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
    }
}

/// A fact's value as desktop draws it (`CardValue`): its words, with only `code`, **bold** and links' words styled;
/// anything else stays as written.
public func cardValue(_ text: String) -> AttributedString {
    var out = AttributedString()
    let pattern = try? NSRegularExpression(pattern: "`([^`]+)`|\\*\\*([^*]+)\\*\\*|\\[([^\\]\\n]+)\\]\\(([^)\\s]+)\\)")
    let whole = text as NSString
    var at = 0
    for match in pattern?.matches(in: text, range: NSRange(location: 0, length: whole.length)) ?? [] {
        if match.range.location > at {
            out += AttributedString(whole.substring(with: NSRange(location: at, length: match.range.location - at)))
        }
        func group(_ index: Int) -> String? {
            let range = match.range(at: index)
            return range.location == NSNotFound ? nil : whole.substring(with: range)
        }
        if let code = group(1) {
            var part = AttributedString(code)
            part.font = MousseType.codeSmall
            part.backgroundColor = MousseColor.sunken
            out += part
        } else if let bold = group(2) {
            var part = AttributedString(bold)
            part.inlinePresentationIntent = .stronglyEmphasized
            out += part
        } else if let link = group(3) {
            var part = AttributedString(link)
            part.foregroundColor = MousseColor.accentText
            part.underlineStyle = .single
            out += part
        }
        at = match.range.location + match.range.length
    }
    if at < whole.length { out += AttributedString(whole.substring(from: at)) }
    return out
}

/// Facts or specs: each label in bold above its value, like a reply's list of bold keys.
public struct FactsCard: View {
    let title: String?
    let rows: [(label: String, value: String)]

    public init(title: String?, rows: [(label: String, value: String)]) {
        self.title = title
        self.rows = rows
    }

    public var body: some View {
        ShowCardPanel(title: title) {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                    VStack(alignment: .leading, spacing: 0) {
                        Text(row.label).font(MousseType.footnote.weight(.semibold)).foregroundStyle(MousseColor.textSecondary)
                        Text(cardValue(row.value)).font(MousseType.callout).foregroundStyle(MousseColor.text)
                    }
                    .accessibilityElement(children: .combine)
                }
            }
            .textSelection(.enabled)
        }
        .accessibilityLabel(title ?? "Facts")
        .accessibilityElement(children: .contain)
    }
}

extension ChecklistMark {
    var label: String {
        switch self {
        case .done: "Done"
        case .doing: "In progress"
        case .todo: "To do"
        case .skipped: "Skipped"
        }
    }
}

/// desktop's circle marks: a ticked circle when done, a dashed one in progress, an empty one to do, a struck one skipped.
public struct ChecklistMarkView: View {
    let mark: ChecklistMark
    public init(mark: ChecklistMark) { self.mark = mark }

    public var body: some View {
        let tint: Color = switch mark {
        case .done: MousseColor.accent
        case .doing: MousseColor.text
        default: MousseColor.textSecondary
        }
        Canvas { context, size in
            let line: CGFloat = 1.5
            let w = size.width
            let ring = Path(ellipseIn: CGRect(x: line / 2, y: line / 2, width: w - line, height: w - line))
            let dash: [CGFloat] = mark == .doing ? [2.5, 2] : []
            context.stroke(ring, with: .color(tint), style: StrokeStyle(lineWidth: line, dash: dash))
            var inner = Path()
            switch mark {
            case .done:
                inner.move(to: CGPoint(x: w * 0.32, y: w * 0.52))
                inner.addLine(to: CGPoint(x: w * 0.45, y: w * 0.65))
                inner.addLine(to: CGPoint(x: w * 0.69, y: w * 0.38))
            case .skipped:
                inner.move(to: CGPoint(x: w * 0.33, y: w / 2))
                inner.addLine(to: CGPoint(x: w * 0.67, y: w / 2))
            default: break
            }
            context.stroke(inner, with: .color(tint), style: StrokeStyle(lineWidth: line, lineCap: .round, lineJoin: .round))
        }
        .frame(width: 15, height: 15)
        .accessibilityHidden(true)
    }
}

/// A checklist: each item with its mark; a skipped one struck through.
public struct ChecklistCard: View {
    let title: String?
    let rows: [ChecklistRow]

    public init(title: String?, rows: [ChecklistRow]) {
        self.title = title
        self.rows = rows
    }

    public var body: some View {
        ShowCardPanel(title: title) {
            VStack(alignment: .leading, spacing: 3) {
                ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                    HStack(alignment: .top, spacing: MousseTokens.space2) {
                        ChecklistMarkView(mark: row.mark).padding(.top, 3)
                        Text(row.text).font(MousseType.callout)
                            .strikethrough(row.mark == .skipped)
                            .foregroundStyle(row.mark == .skipped ? MousseColor.textSecondary : MousseColor.text)
                    }
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel("\(row.mark.label): \(row.text)")
                }
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(title ?? "Checklist")
    }
}

/// A thin bar filled to `fraction` (0 to 1) in the accent colour.
public struct MousseProgressBar: View {
    let fraction: Double
    public init(fraction: Double) { self.fraction = fraction }

    public var body: some View {
        GeometryReader { geometry in
            ZStack(alignment: .leading) {
                Capsule().fill(MousseColor.text.opacity(0.10))
                Capsule().fill(MousseColor.accent).frame(width: geometry.size.width * min(1, max(0, fraction)))
            }
        }
        .frame(height: 6)
    }
}

/// Progress: its label and "done of total", the bar, and a note.
public struct ProgressCard: View {
    let label: String
    let done: UInt64
    let total: UInt64
    let note: String?

    public init(label: String, done: UInt64, total: UInt64, note: String?) {
        self.label = label
        self.done = done
        self.total = total
        self.note = note
    }

    public var body: some View {
        ShowCardPanel {
            HStack(alignment: .top, spacing: MousseTokens.space3) {
                Text(label).font(MousseType.callout).foregroundStyle(MousseColor.text)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Text("\(done) of \(total)").font(MousseType.callout.monospacedDigit()).foregroundStyle(MousseColor.textSecondary)
            }
            MousseProgressBar(fraction: total > 0 ? Double(done) / Double(total) : 0)
                .padding(.vertical, 2)
                .accessibilityElement()
                .accessibilityLabel(label)
                .accessibilityValue("\(done) of \(total)")
            if let note {
                Text(note).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
            }
        }
    }
}

/// A card Mousse made (an automation, a watcher, an offer, a sandbox): its icon, title, lines and where to act on it.
public struct NoticeCard: View {
    let icon: MousseIcon
    let title: String
    let lines: [String]
    let footnote: String?

    public init(icon: MousseIcon, title: String, lines: [String], footnote: String?) {
        self.icon = icon
        self.title = title
        self.lines = lines
        self.footnote = footnote
    }

    public var body: some View {
        ShowCardPanel {
            HStack(spacing: MousseTokens.space2) {
                IconView(icon: icon, size: 16, color: MousseColor.textSecondary)
                Text(title).font(MousseType.subhead.weight(.semibold)).foregroundStyle(MousseColor.text)
            }
            ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                Text(line).font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
            }
            if let footnote {
                Text(footnote).font(MousseType.footnote).foregroundStyle(MousseColor.textMuted)
            }
        }
        .accessibilityElement(children: .combine)
    }
}
