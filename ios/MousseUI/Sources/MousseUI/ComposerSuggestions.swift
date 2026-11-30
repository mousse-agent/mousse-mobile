import SwiftUI

/// One row of a composer's suggestion list: what someone picks after typing `/` or `@`.
public struct Suggestion: Identifiable {
    /// Stable across refreshes; used as the list key.
    public let key: String
    /// What the row is called, written as it is typed (`/steer`, `review`, `src/app.ts`).
    public let title: String
    /// One line on what it does.
    public var detail: String?
    public let icon: MousseIcon
    /// What to type after it, shown after the title (`<prompt>`).
    public var hint: String?
    /// A short tag at the end of the row, such as where a skill comes from.
    public var badge: String?
    /// The icon tile's colour; the accent when nil.
    public var tint: Color?

    public init(key: String, title: String, detail: String? = nil, icon: MousseIcon, hint: String? = nil,
                badge: String? = nil, tint: Color? = nil) {
        self.key = key
        self.title = title
        self.detail = detail
        self.icon = icon
        self.hint = hint
        self.badge = badge
        self.tint = tint
    }

    public var id: String { key }
    var spoken: String { [title, hint, detail, badge].compactMap { $0 }.joined(separator: ", ") }
}

/// A titled run of rows; a nil title shows the rows without a heading.
public struct SuggestionSection: Identifiable {
    public let title: String?
    public let items: [Suggestion]
    public init(title: String?, items: [Suggestion]) {
        self.title = title
        self.items = items
    }
    public var id: String { title ?? "" }
}

/// The list that opens above a composer while `/` or `@` is typed, WhatsApp's mention list in Mousse's look: a raised
/// card docked on the composer (and so on the keyboard), grouped rows with an icon tile, the name, the one-line
/// description and a 56pt touch target. It scrolls inside its own height, which shrinks to one row in landscape. With
/// no rows it shows `note` (an empty result or a failure) or, while `loading`, a spinner line.
public struct ComposerSuggestions: View {
    let sections: [SuggestionSection]
    var label: String
    var loading: Bool
    var note: String?
    var noteTone: Tone
    var room: CGFloat?
    let onPick: (Suggestion) -> Void
    @Environment(\.verticalSizeClass) private var vertical

    /// `room` is the height there is where it is placed, such as above a composer; it never grows past it.
    public init(sections: [SuggestionSection], label: String = "Suggestions", loading: Bool = false, note: String? = nil,
                noteTone: Tone = .neutral, room: CGFloat? = nil, onPick: @escaping (Suggestion) -> Void) {
        self.sections = sections
        self.label = label
        self.loading = loading
        self.note = note
        self.noteTone = noteTone
        self.room = room
        self.onPick = onPick
    }

    private static let rowHeight: CGFloat = 56
    private static let headerHeight: CGFloat = 26
    private var shown: [SuggestionSection] { sections.filter { !$0.items.isEmpty } }
    /// About one row while typing in landscape, where only a strip stays above the keyboard.
    private var maxHeight: CGFloat { max(56, min(vertical == .compact ? 56 : 312, room ?? .infinity)) }
    /// With room for about one row (typing in landscape) the rows go without headings.
    private var headings: Bool { maxHeight >= 120 }
    /// Sized to its rows up to `maxHeight`, so a short list stays short.
    private var height: CGFloat {
        let rows = CGFloat(shown.reduce(0) { $0 + $1.items.count }) * Self.rowHeight
        let headers = headings ? CGFloat(shown.filter { $0.title != nil }.count) * Self.headerHeight : 0
        return min(maxHeight, rows + headers + (note == nil ? (headings ? 12 : 0) : 40))
    }

    public var body: some View {
        Group {
            if shown.isEmpty {
                HStack(spacing: 8) {
                    if loading { Spinner(size: 14, color: MousseColor.textSecondary) }
                    Text(note ?? (loading ? "Loading…" : "Nothing matches"))
                        .font(MousseType.callout)
                        .foregroundStyle(note != nil ? noteTone.color : MousseColor.textSecondary)
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, MousseTokens.space4)
                .frame(minHeight: 48)
            } else {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        ForEach(shown) { section in
                            if headings, let title = section.title {
                                Text(title).font(MousseType.caption).foregroundStyle(MousseColor.textSecondary)
                                    .padding(.horizontal, MousseTokens.space4).padding(.top, 8).padding(.bottom, 2)
                                    .frame(height: Self.headerHeight, alignment: .bottomLeading)
                                    .accessibilityAddTraits(.isHeader)
                            }
                            ForEach(section.items) { item in
                                SuggestionRow(item: item) { onPick(item) }
                            }
                        }
                        if let note {
                            Text(note).font(MousseType.footnote).foregroundStyle(noteTone.color)
                                .padding(.horizontal, MousseTokens.space4).padding(.vertical, 6)
                        }
                    }
                    .padding(.vertical, headings ? 6 : 0)
                }
                .frame(height: height)
            }
        }
        .frame(maxWidth: .infinity)
        .lit(RoundedRectangle(cornerRadius: MousseTokens.radiusComposer, style: .continuous), kind: .sheet)
        .clipShape(RoundedRectangle(cornerRadius: MousseTokens.radiusComposer, style: .continuous))
        .accessibilityElement(children: .contain)
        .accessibilityLabel(label)
    }
}

private struct SuggestionRow: View {
    let item: Suggestion
    let pick: () -> Void

    var body: some View {
        Button(action: pick) {
            HStack(spacing: MousseTokens.space3) {
                IconTile(icon: item.icon, color: item.tint ?? MousseColor.accentText, size: 36)
                VStack(alignment: .leading, spacing: 1) {
                    (Text(item.title).foregroundColor(MousseColor.text)
                        + Text(item.hint.map { "  " + $0 } ?? "").foregroundColor(MousseColor.textMuted))
                        .font(MousseType.subhead).lineLimit(1)
                    if let detail = item.detail, !detail.isEmpty {
                        Text(detail).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary).lineLimit(1)
                    }
                }
                Spacer(minLength: 0)
                if let badge = item.badge {
                    Text(badge).font(MousseType.caption).foregroundStyle(MousseColor.textMuted).lineLimit(1)
                }
            }
            .padding(.horizontal, MousseTokens.space3)
            .frame(minHeight: 56)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(item.spoken)
        .accessibilityAddTraits(.isButton)
    }
}

/// A one-line reminder above a composer of what to type next for a picked command (`/steer  <prompt>` and what it
/// does), with a button to drop the command. It sits where `ComposerSuggestions` was.
public struct ComposerHint: View {
    let item: Suggestion
    let onDismiss: () -> Void

    public init(item: Suggestion, onDismiss: @escaping () -> Void) {
        self.item = item
        self.onDismiss = onDismiss
    }

    public var body: some View {
        HStack(spacing: 8) {
            IconView(icon: item.icon, size: 16, color: MousseColor.accentText)
            (Text(item.title).foregroundColor(MousseColor.accentText)
                + Text(item.hint.map { "  " + $0 } ?? "").foregroundColor(MousseColor.text)
                + Text(item.detail.map { "  ·  " + $0 } ?? "").foregroundColor(MousseColor.textSecondary))
                .font(MousseType.footnote).lineLimit(1)
                .accessibilityLabel([item.title, item.hint, item.detail].compactMap { $0 }.joined(separator: ", "))
            Spacer(minLength: 0)
            IconButton(icon: MousseIcons.close, label: "Remove \(item.title)", size: 15, action: onDismiss)
        }
        .padding(.leading, MousseTokens.space3)
        .background(MousseColor.accentTint, in: Capsule())
        // Solid underneath: it floats over the transcript.
        .background(MousseColor.raised, in: Capsule())
    }
}

/// A small button for a composer's control row that opens a suggestion list, such as `/` for commands, so nobody has
/// to find the key. Shown pressed while its list is open.
public struct ComposerListButton: View {
    let icon: MousseIcon
    let label: String
    let open: Bool
    var enabled: Bool
    let action: () -> Void

    public init(icon: MousseIcon, label: String, open: Bool, enabled: Bool = true, action: @escaping () -> Void) {
        self.icon = icon
        self.label = label
        self.open = open
        self.enabled = enabled
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            IconView(icon: icon, size: 18, color: open ? MousseColor.accentText : MousseColor.textSecondary)
                .padding(4)
                .background(open ? MousseColor.accentTint : Color.clear, in: Capsule())
                .frame(minWidth: 36, minHeight: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!enabled)
        .opacity(enabled ? 1 : 0.5)
        .accessibilityLabel(label)
        .accessibilityAddTraits(open ? .isSelected : [])
    }
}
