import SwiftUI

/// How a notice line reads at a glance, as desktop's dot: done and stopped stay quiet.
public enum SystemTone: Sendable {
    case done, failed, stopped, asking, waiting
}

/// A piece of what a notice line opens on: words, or output in a monospace block.
public struct SystemWords: Hashable, Sendable {
    public let text: String
    public let mono: Bool

    public init(text: String, mono: Bool) {
        self.text = text
        self.mono = mono
    }
}

/// One line of a notice: who or what (`name`), what happened (`detail`), and what a tap opens.
public struct SystemLine {
    public let icon: MousseIcon
    public let name: String
    public let detail: String
    public let tone: SystemTone
    public let words: [SystemWords]

    public init(icon: MousseIcon, name: String, detail: String, tone: SystemTone, words: [SystemWords]) {
        self.icon = icon
        self.name = name
        self.detail = detail
        self.tone = tone
        self.words = words
    }
}

/// A notice from Mousse in a transcript (a background command ended, a subagent finished, a wake-up is due): never the
/// person's bubble. Quiet lines on the left, each an icon, a name and what happened; a line with more to read opens in
/// place on it, output in a monospace block. Desktop's notice rows.
public struct SystemRow: View {
    public let lines: [SystemLine]
    public let more: Int

    public init(lines: [SystemLine], more: Int = 0) {
        self.lines = lines
        self.more = more
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(lines.enumerated()), id: \.offset) { _, line in SystemLineRow(line: line) }
            if more > 0 {
                Text("and \(more) more").font(MousseType.callout).foregroundStyle(MousseColor.textMuted)
                    .padding(.leading, 24).frame(minHeight: 32)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.vertical, 4)
    }
}

private struct SystemLineRow: View {
    let line: SystemLine
    @State private var open = false

    private var tint: Color {
        switch line.tone {
        case .failed: MousseColor.danger
        case .asking: MousseColor.warning
        default: MousseColor.textMuted
        }
    }

    var body: some View {
        let canOpen = !line.words.isEmpty
        VStack(alignment: .leading, spacing: 4) {
            Button { open.toggle() } label: {
                HStack(spacing: 0) {
                    IconView(icon: line.icon, size: 14, color: tint).padding(.trailing, 10)
                    Text(line.name).font(MousseType.callout).foregroundStyle(MousseColor.textSecondary).lineLimit(1)
                    if !line.detail.isEmpty {
                        Text(line.detail).font(MousseType.callout)
                            .foregroundStyle(line.tone == .failed ? MousseColor.danger : MousseColor.textMuted)
                            .lineLimit(1).padding(.leading, 6)
                    }
                    if canOpen {
                        IconView(icon: MousseIcons.chevronRight, size: 13, color: MousseColor.textMuted.opacity(0.7))
                            .rotationEffect(.degrees(open ? 90 : 0)).padding(.leading, 4)
                    }
                    Spacer(minLength: 0)
                }
                .frame(minHeight: 40)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(!canOpen)
            .accessibilityElement(children: .combine)
            .accessibilityLabel("Notice from Mousse: \(line.name) \(line.detail)")
            .accessibilityHint(canOpen ? (open ? "Hides details" : "Shows details") : "")
            if open && canOpen {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(Array(line.words.enumerated()), id: \.offset) { _, part in
                        if part.mono {
                            Text(part.text).font(MousseType.codeSmall).foregroundStyle(MousseColor.text)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(10)
                                .background(MousseColor.sunken, in: RoundedRectangle(cornerRadius: MousseTokens.radiusCode, style: .continuous))
                        } else {
                            Text(part.text).font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
                        }
                    }
                }
                .textSelection(.enabled)
                .padding(.leading, 24).padding(.bottom, 8)
            }
        }
    }
}

/// Who wrote a message another agent or one of the owner's bots sent into a thread, over its bubble: "Agent · <its
/// thread>", or the bot's name. Desktop's sender header.
public struct SenderLabel: View {
    public let name: String
    public let thread: String?

    public init(name: String, thread: String? = nil) {
        self.name = name
        self.thread = thread
    }

    public var body: some View {
        HStack(spacing: 6) {
            IconView(icon: MousseIcons.mouse, size: 13, color: MousseColor.textSecondary)
            Text(name).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary).lineLimit(1)
            if let thread, !thread.isEmpty {
                Text("· \(thread)").font(MousseType.footnote).foregroundStyle(MousseColor.textMuted).lineLimit(1)
            }
        }
        .padding(.bottom, 6)
        .accessibilityElement(children: .combine)
    }
}

/// Over a message the person sent into a turn that was already running: desktop's "Steer".
public struct SteerLabel: View {
    public init() {}

    public var body: some View {
        HStack(spacing: 4) {
            IconView(icon: MousseIcons.steer, size: 12, color: MousseColor.textMuted)
            Text("Steer").font(MousseType.footnote).foregroundStyle(MousseColor.textMuted)
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel("Steer: sent into the reply while it ran")
    }
}
