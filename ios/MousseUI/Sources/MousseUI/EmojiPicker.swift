import SwiftUI

/// One emoji of a picker: what goes into the text and the name VoiceOver says for it.
public struct EmojiItem: Hashable, Identifiable {
    public let emoji: String
    public let name: String
    public var id: String { emoji }

    public init(emoji: String, name: String) {
        self.emoji = emoji
        self.name = name
    }
}

/// A tab of the picker and its run of emoji: the recent ones, or a group such as smileys or flags.
public struct EmojiGroup: Identifiable {
    public let id: String
    public let title: String
    public let icon: MousseIcon
    public let items: [EmojiItem]

    public init(id: String, title: String, icon: MousseIcon, items: [EmojiItem]) {
        self.id = id
        self.title = title
        self.icon = icon
        self.items = items
    }
}

extension MousseIcons {
    /// The tab icon for a group id: `recent`, or one of Unicode's groups as the core names them; a smile otherwise.
    public static func emojiGroup(_ id: String) -> MousseIcon {
        switch id {
        case "recent": return recent
        case "people": return emojiPeople
        case "animals": return emojiAnimals
        case "food": return emojiFood
        case "travel": return emojiTravel
        case "activities": return emojiActivities
        case "objects": return emojiObjects
        case "symbols": return emojiSymbols
        case "flags": return emojiFlags
        default: return smile
        }
    }
}

public enum EmojiPickerMetrics {
    /// The searching layout's height: the search field and one row of results, above the keyboard.
    public static let searchingHeight: CGFloat = 100
}

private let cell: CGFloat = 44
private let fieldRow: CGFloat = 54

/// An emoji panel that sits where the keyboard was, `height` tall, in two layouts the caller switches between with
/// `searching`:
///
/// - full: a search field with backspace beside it, a tab per group (in the order given, so Recent first when the
///   caller puts it first), and one grid of every group that scrolls across them with the tab following;
/// - searching: the search field, with the keyboard under the panel, and one row of results.
///
/// Tapping the field focuses it and calls `onSearchFocus(true)`: the caller then switches to the searching layout
/// (`EmojiPickerMetrics.searchingHeight`) and the keyboard comes up for the field. The back arrow, the keyboard's Done
/// key or the field losing focus calls it with false. When the caller switches back (also when the keyboard was
/// closed some other way), the field lets go of focus and clears. `search` answers a query at once; a blank query
/// shows the first group. Backspace repeats while held. Each emoji is labelled with its name; all are drawn with the
/// system font. `initialQuery` fills the field the first time, for example to show results without a keyboard.
public struct EmojiPicker: View {
    public let groups: [EmojiGroup]
    public let searching: Bool
    public let height: CGFloat
    public let onPick: (EmojiItem) -> Void
    public let onBackspace: () -> Void
    public let onSearchFocus: (Bool) -> Void
    public let search: (String) -> [EmojiItem]
    @State private var query: String
    @State private var current = 0
    @FocusState private var focused: Bool

    public init(groups: [EmojiGroup], searching: Bool, height: CGFloat, onPick: @escaping (EmojiItem) -> Void,
                onBackspace: @escaping () -> Void, onSearchFocus: @escaping (Bool) -> Void,
                search: @escaping (String) -> [EmojiItem], initialQuery: String = "") {
        self.groups = groups.filter { !$0.items.isEmpty }
        self.searching = searching
        self.height = height
        self.onPick = onPick
        self.onBackspace = onBackspace
        self.onSearchFocus = onSearchFocus
        self.search = search
        _query = State(initialValue: initialQuery)
    }

    public var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 4) {
                if searching {
                    IconButton(icon: MousseIcons.back, label: "Close emoji search", size: 20) { focused = false }
                }
                field
                if !searching { BackspaceButton(action: onBackspace) }
            }
            .padding(.leading, searching ? 2 : 12)
            .padding(.trailing, searching ? 12 : 2)
            .frame(height: fieldRow)
            if searching { results } else { grid }
        }
        .frame(maxWidth: .infinity)
        .frame(height: height, alignment: .top)
        .background(MousseColor.chrome)
        .overlay(alignment: .top) { Rectangle().fill(MousseColor.line).frame(height: 1) }
        .clipped()
        .onChange(of: focused) { onSearchFocus($0) }
        .onChange(of: searching) { now in
            if !now {
                focused = false
                query = ""
            }
        }
    }

    private var field: some View {
        HStack(spacing: 8) {
            IconView(icon: MousseIcons.search, size: 17, color: MousseColor.textMuted)
            TextField("Search emoji", text: $query)
                .font(MousseType.body).foregroundStyle(MousseColor.text).tint(MousseColor.accent)
                .focused($focused)
                .submitLabel(.done)
                .onSubmit { focused = false }
                .disableAutocorrection(true)
                .accessibilityLabel("Search emoji")
            if !query.isEmpty {
                Button { query = "" } label: {
                    IconView(icon: MousseIcons.close, size: 14, color: MousseColor.textSecondary)
                        .frame(width: 32, height: 32).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Clear search")
            }
        }
        .padding(.leading, 12).padding(.trailing, query.isEmpty ? 12 : 4)
        .frame(minHeight: 40)
        .background(MousseColor.pressed, in: Capsule())
    }

    private func emojiCell(_ item: EmojiItem) -> some View {
        Button { onPick(item) } label: {
            Text(item.emoji)
                .font(.system(size: 30))
                .lineLimit(1)
                .frame(minWidth: cell, maxWidth: .infinity, minHeight: cell + 2)
                .contentShape(Rectangle())
        }
        .buttonStyle(EmojiCellStyle())
        .accessibilityLabel(item.name)
    }

    private func tabs(_ proxy: ScrollViewProxy) -> some View {
        HStack(spacing: 0) {
            ForEach(Array(groups.enumerated()), id: \.element.id) { index, group in
                let selected = index == current
                Button {
                    current = index
                    proxy.scrollTo("heading:\(group.id)", anchor: .top)
                } label: {
                    IconView(icon: group.icon, size: 19, color: selected ? MousseColor.accentText : MousseColor.textSecondary)
                        .frame(width: 34, height: 28)
                        .background(selected ? MousseColor.accentTint : .clear, in: Capsule())
                        .frame(maxWidth: .infinity, minHeight: cell)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(group.title)
                .accessibilityAddTraits(selected ? [.isSelected] : [])
            }
        }
        .padding(.horizontal, 4)
    }

    private var grid: some View {
        ScrollViewReader { proxy in
            VStack(spacing: 0) {
                tabs(proxy)
                ScrollView {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: cell), spacing: 0)], alignment: .leading, spacing: 0) {
                        ForEach(Array(groups.enumerated()), id: \.element.id) { index, group in
                            Section {
                                ForEach(group.items) { emojiCell($0) }
                            } header: {
                                Text(group.title)
                                    .font(MousseType.caption).foregroundStyle(MousseColor.textSecondary)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .padding(.leading, 10).padding(.top, 10).padding(.bottom, 2)
                                    .accessibilityAddTraits(.isHeader)
                                    .background(GeometryReader { geometry in
                                        Color.clear.preference(key: HeadingTops.self,
                                                               value: [index: geometry.frame(in: .named("emoji-grid")).minY])
                                    })
                                    .id("heading:\(group.id)")
                            }
                        }
                    }
                    .padding(.horizontal, 4).padding(.bottom, 8)
                }
                .coordinateSpace(name: "emoji-grid")
                .onPreferenceChange(HeadingTops.self) { tops in
                    if let index = followedGroup(tops) { current = index }
                }
            }
        }
    }

    /// The group under the top of the grid, from where the headings drawn now sit; nil when none is drawn (the middle
    /// of a long group), which keeps the tab as it is.
    private func followedGroup(_ tops: [Int: CGFloat]) -> Int? {
        if let above = tops.filter({ $0.value <= 12 }).max(by: { $0.value < $1.value }) { return above.key }
        if let below = tops.min(by: { $0.value < $1.value }) { return max(0, below.key - 1) }
        return nil
    }

    private var results: some View {
        let found = query.trimmingCharacters(in: .whitespaces).isEmpty ? (groups.first?.items ?? []) : search(query)
        return Group {
            if found.isEmpty {
                Text("No emoji found")
                    .font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
                    .frame(maxWidth: .infinity, minHeight: cell, alignment: .leading)
                    .padding(.horizontal, 16)
            } else {
                ScrollView(.horizontal, showsIndicators: false) {
                    LazyHStack(spacing: 0) {
                        ForEach(found) { emojiCell($0).frame(width: cell + 2) }
                    }
                    .padding(.horizontal, 8)
                }
                // A new answer starts at its best match.
                .id(query)
                .frame(height: cell + 2)
            }
        }
    }
}

private struct HeadingTops: PreferenceKey {
    static var defaultValue: [Int: CGFloat] = [:]
    static func reduce(value: inout [Int: CGFloat], nextValue: () -> [Int: CGFloat]) {
        value.merge(nextValue()) { $1 }
    }
}

private struct EmojiCellStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .background(configuration.isPressed ? MousseColor.pressed : .clear,
                        in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
    }
}

/// Backspace that acts once on a touch and keeps acting while held, as a keyboard's does.
private struct BackspaceButton: View {
    let action: () -> Void
    @State private var held = false
    @State private var repeating: Timer?

    var body: some View {
        IconView(icon: MousseIcons.backspace, size: 22, color: MousseColor.textSecondary)
            .frame(width: 40, height: 40)
            .background(held ? MousseColor.pressed : .clear, in: Circle())
            .frame(width: 44, height: 44)
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 0)
                .onChanged { _ in
                    guard !held else { return }
                    held = true
                    action()
                    repeating = Timer.scheduledTimer(withTimeInterval: 0.4, repeats: false) { _ in
                        repeating = Timer.scheduledTimer(withTimeInterval: 0.06, repeats: true) { _ in action() }
                    }
                }
                .onEnded { _ in stop() })
            .onDisappear { stop() }
            .accessibilityElement()
            .accessibilityLabel("Backspace")
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { action() }
    }

    private func stop() {
        held = false
        repeating?.invalidate()
        repeating = nil
    }
}
