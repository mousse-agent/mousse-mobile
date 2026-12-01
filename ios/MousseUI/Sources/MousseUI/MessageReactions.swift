import SwiftUI

/// Quick reactions over a selected message, as a chat app's long-press row: a few emoji, the ones already yours lit,
/// and `onMore` for any other.
public struct QuickReactions: View {
    let emoji: [String]
    let mine: Set<String>
    let onPick: (String) -> Void
    let onMore: (() -> Void)?

    public init(emoji: [String], mine: Set<String> = [], onMore: (() -> Void)? = nil, onPick: @escaping (String) -> Void) {
        self.emoji = emoji
        self.mine = mine
        self.onMore = onMore
        self.onPick = onPick
    }

    public var body: some View {
        HStack(spacing: 0) {
            ForEach(emoji, id: \.self) { item in
                ReactionCell(emoji: item, on: mine.contains(item), size: MousseTokens.touch, font: 26) { onPick(item) }
            }
            if let onMore {
                IconButton(icon: MousseIcons.plus, label: "More reactions", action: onMore)
            }
        }
        .padding(.horizontal, 4)
        .lit(Capsule(), fill: MousseColor.elevated, kind: .pill)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("React to this message")
    }
}

/// Every reaction a message offers, as desktop's grid after "More reactions": `columns` to a row, the one already yours
/// lit.
public struct ReactionGrid: View {
    let emoji: [String]
    let mine: Set<String>
    let columns: Int
    let onPick: (String) -> Void

    public init(emoji: [String], mine: Set<String> = [], columns: Int = 8, onPick: @escaping (String) -> Void) {
        self.emoji = emoji
        self.mine = mine
        self.columns = columns
        self.onPick = onPick
    }

    public var body: some View {
        let rows = stride(from: 0, to: emoji.count, by: columns).map { Array(emoji[$0..<min($0 + columns, emoji.count)]) }
        VStack(spacing: 0) {
            ForEach(rows.indices, id: \.self) { index in
                HStack(spacing: 0) {
                    ForEach(rows[index], id: \.self) { item in
                        ReactionCell(emoji: item, on: mine.contains(item), size: 38, font: 22) { onPick(item) }
                    }
                }
            }
        }
        .padding(6)
        .lit(RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous), fill: MousseColor.elevated)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Reactions")
    }
}

/// One emoji to react with: lit when it is yours, and then a tap takes it back.
private struct ReactionCell: View {
    let emoji: String
    let on: Bool
    let size: CGFloat
    let font: CGFloat
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(emoji).font(.system(size: font))
                .frame(width: size - 6, height: size - 6)
                .background(Circle().fill(on ? MousseColor.accentTint : Color.clear))
                .frame(width: size, height: size)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(on ? "Remove your reaction \(emoji)" : "React \(emoji)")
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// A reaction under a message: the emoji, how many gave it, and whether you are one of them.
public struct ReactionChipItem: Hashable {
    public let emoji: String
    public let count: Int
    public let mine: Bool
    public let pending: Bool

    public init(emoji: String, count: Int, mine: Bool, pending: Bool = false) {
        self.emoji = emoji
        self.count = count
        self.mine = mine
        self.pending = pending
    }
}

/// Reactions under a message as small chips. A tap on your own takes it back; a tap on another's adds yours. A chip on
/// its way is dimmed.
public struct ReactionChips: View {
    let chips: [ReactionChipItem]
    let enabled: Bool
    let onToggle: (String) -> Void

    public init(chips: [ReactionChipItem], enabled: Bool = true, onToggle: @escaping (String) -> Void) {
        self.chips = chips
        self.enabled = enabled
        self.onToggle = onToggle
    }

    public var body: some View {
        HStack(spacing: 6) {
            ForEach(chips, id: \.emoji) { chip in
                Button { onToggle(chip.emoji) } label: {
                    HStack(spacing: 4) {
                        Text(chip.emoji).font(.system(size: 15))
                        if chip.count > 1 {
                            Text("\(chip.count)").font(MousseType.caption)
                                .foregroundStyle(chip.mine ? MousseColor.accentText : MousseColor.textSecondary)
                        }
                    }
                    .padding(.horizontal, 9)
                    .frame(minHeight: 32)
                    .background(Capsule().fill(chip.mine ? MousseColor.accentTint : MousseColor.pressed))
                    .overlay(Capsule().strokeBorder(chip.mine ? MousseColor.accent.opacity(0.5) : Color.clear, lineWidth: 1))
                    .opacity(chip.pending ? 0.6 : 1)
                    .contentShape(Capsule())
                }
                .buttonStyle(.plain)
                .disabled(!enabled)
                .accessibilityLabel(chip.mine ? "Your reaction \(chip.emoji)" : chip.emoji)
                .accessibilityHint(chip.mine ? "Removes your reaction" : "Adds your reaction")
            }
        }
    }
}
