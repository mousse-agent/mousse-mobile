import Foundation

/// The emoji `EmojiPicker` offers on this iPhone: the core's list (Unicode's, by group) up to the Emoji version this
/// iOS draws, so none shows as a box.
enum EmojiCatalog {
    /// The newest Emoji version this iOS draws (iOS 17.4 draws 15.1).
    static let emojiVersion: Double = {
        let os = ProcessInfo.processInfo.operatingSystemVersion
        return emojiVersionForIos(major: UInt32(clamping: os.majorVersion), minor: UInt32(clamping: os.minorVersion))
    }()

    /// Unicode's groups in order, holding what this iPhone draws.
    static let groups: [EmojiGroup] = emojiGroups(maxVersion: emojiVersion).map { group in
        EmojiGroup(id: group.id, title: group.title, icon: MousseIcons.emojiGroup(group.id),
                   items: group.items.map { EmojiItem(emoji: $0.emoji, name: $0.name) })
    }

    private static let names: [String: String] = Dictionary(
        groups.flatMap(\.items).map { ($0.emoji, $0.name) }, uniquingKeysWith: { first, _ in first })

    /// The emoji this iPhone draws whose names match `query`, best first, at most `limit`.
    static func search(_ query: String, limit: UInt32 = 60) -> [EmojiItem] {
        emojiSearch(query: query, limit: limit, maxVersion: emojiVersion).map { EmojiItem(emoji: $0.emoji, name: $0.name) }
    }

    /// The Recent tab for the stored picks this iPhone still draws, or nil when there are none.
    static func recent(_ picks: [String]) -> EmojiGroup? {
        let items = picks.compactMap { emoji in names[emoji].map { EmojiItem(emoji: emoji, name: $0) } }
        return items.isEmpty ? nil : EmojiGroup(id: "recent", title: "Recent", icon: MousseIcons.emojiGroup("recent"), items: items)
    }
}

/// The emoji picked last on this iPhone, newest first, at most 32 (the core's `emojiRecentAfter` keeps the rule).
struct EmojiRecents {
    var defaults: UserDefaults = .standard
    private static let key = "emoji-recent"

    func load() -> [String] { defaults.stringArray(forKey: Self.key) ?? [] }

    /// Puts `emoji` first and returns the new list.
    @discardableResult
    func add(_ emoji: String) -> [String] {
        let next = emojiRecentAfter(recent: load(), picked: emoji)
        defaults.set(next, forKey: Self.key)
        return next
    }
}
