import SwiftUI

/// What the composer does with a picked row or a typed command.
enum ComposerCommandAction {
    /// Run a command now: `stop` or `new`.
    case run(String)
    /// Put this in the field and keep typing.
    case edit(String)
}

/// What a thread composer's list shows. `midMessage`: a `/` after a space or a line break, which lists skills and puts
/// the pick where it was typed.
enum CommandView {
    case slash([MobileSuggestionSection], query: String, midMessage: Bool)
    case mention([MobileSuggestion], query: String)
    case hint(MobileSuggestion)
}

/// The text before and after the caret. SwiftUI's field doesn't say where its caret is, so it is the end of the text.
func caretSplit(_ text: String) -> (before: String, after: String) { (text, "") }

/// The text after a pick replaced the word before the caret (the `/query` or `@query`), with a space after it.
func tokenEdit(_ text: String, replacement: String) -> String {
    let split = caretSplit(text)
    let edit = replaceTokenAtCaret(before: split.before, after: split.after, replacement: replacement)
    return edit.before + edit.after
}

/// A thread composer's `/` and `@` lists, as desktop's: the commands and skills the thread's computer offers
/// (`composer.options`), kept per thread so they open at once and read again in the background, recent picks first, and
/// the thread's files for `@`. They open only from what is typed. The phone runs the commands itself through its own
/// calls, as desktop's window does; a picked skill is written `@name` and goes with the message as its skill.
@MainActor
final class ComposerCommands: ObservableObject {
    let controls: MobileThreadActions
    let computer: String
    let canStartThread: Bool
    @Published private(set) var items: [MobileSuggestion]
    @Published private var loading = false
    @Published private var failure: String?
    @Published private var files: MobileFileMatches?
    /// Opened by picking `/skills`: only the skills, before anything is typed.
    @Published private(set) var browsing: MobileSuggestionGroup?
    /// Closed with Escape or by leaving the field; the next keystroke opens it again, as on desktop.
    @Published private(set) var dismissed = false

    init(controls: MobileThreadActions, computer: String, canStartThread: Bool) {
        self.controls = controls
        self.computer = computer
        self.canStartThread = canStartThread
        items = controls.keptSuggestions().items
    }

    private var recentKey: String { "composer-command-recents." + computer }
    private var recent: [String] { UserDefaults.standard.stringArray(forKey: recentKey) ?? [] }

    private func remember(_ item: MobileSuggestion) {
        let key = suggestionRecentKey(item: item)
        UserDefaults.standard.set(Array(([key] + recent.filter { $0 != key }).prefix(8)), forKey: recentKey)
    }

    /// The rows the phone can act on: `/new` only where a new thread can be started, `/skills` only with skills.
    private var offered: [MobileSuggestion] {
        let anySkill = items.contains { $0.kind == .skill }
        return items.filter {
            $0.kind == .skill || (($0.name != "new" || canStartThread) && ($0.name != "skills" || anySkill))
        }
    }

    func refresh() async {
        loading = true
        defer { loading = false }
        let read = await controls.suggestions()
        if read.failure == nil || !read.items.isEmpty { items = read.items }
        failure = read.failure
    }

    func searchFiles(_ query: String) async {
        try? await Task.sleep(nanoseconds: 150_000_000)
        guard !Task.isCancelled else { return }
        files = await controls.searchFiles(query: query)
    }

    /// Typing closes the skills list `/skills` opened, and opens a list Escape closed.
    func typed() {
        if browsing != nil { browsing = nil }
        if dismissed { dismissed = false }
    }

    func dismiss() {
        if browsing != nil { browsing = nil }
        if !dismissed { dismissed = true }
    }

    /// The command a message is, for the composer to run instead of sending; unknown `/words` send as written.
    func command(_ text: String) -> MobileSlashCommand? { slashCommand(text: text, items: offered) }

    /// A message's `@skill` token: the skill to send it with, and the text without it.
    func skill(in text: String) -> MobileSkillToken? { takeSkillToken(text: text, skills: items) }

    /// What the list shows for the field, as desktop's composer: the commands and skills for a message that is `/` and
    /// one word, the skills for `/skills …` or for a `/` after a space or a line break, the skills and files for an `@`
    /// word, each read up to the caret; nothing after Escape until the next keystroke.
    func view(_ text: String) -> CommandView? {
        if dismissed { return nil }
        let skills = offered.filter { $0.kind == .skill }
        let caret = caretSplit(text)
        if browsing == .skills {
            return .slash(slashSections(items: skills, query: "", recent: recent), query: "", midMessage: false)
        }
        if let filter = skillsFilter(text), !skills.isEmpty {
            return .slash(slashSections(items: skills, query: filter, recent: recent), query: filter, midMessage: false)
        }
        if let query = slashQuery(text: text) {
            return .slash(slashSections(items: offered, query: query, recent: recent), query: query, midMessage: false)
        }
        if !skills.isEmpty, let query = skillSlashQuery(before: caret.before, after: caret.after) {
            return .slash(slashSections(items: skills, query: query, recent: recent), query: query, midMessage: true)
        }
        if let query = mentionQuery(text: caret.before) {
            return .mention(mentionSkills(skills: skills, query: query), query: query)
        }
        if let found = command(text), found.item.hint != nil, found.argument.isEmpty, found.item.name != "skills" {
            return .hint(found.item)
        }
        return nil
    }

    private func skillsFilter(_ text: String) -> String? {
        let lower = text.lowercased()
        guard lower == "/skills" || lower.hasPrefix("/skills ") else { return nil }
        return String(text.dropFirst("/skills".count)).trimmingCharacters(in: .whitespaces)
    }

    func note(for sections: [MobileSuggestionSection]) -> (String?, Tone) {
        if !sections.isEmpty { return (nil, .neutral) }
        if items.isEmpty, let failure { return ("Couldn’t load commands. \(failure)", .danger) }
        if items.isEmpty && loading { return (nil, .neutral) }
        if items.isEmpty { return ("This computer offers no commands for phones.", .neutral) }
        return ("Nothing matches. Send it as a message.", .neutral)
    }

    var loadingRows: Bool { loading && items.isEmpty }

    func fileRows(_ query: String) -> ([Suggestion], String?) {
        guard let found = files, found.query == query else { return ([], nil) }
        return (found.items.map {
            Suggestion(key: "file:" + $0.path, title: $0.path, icon: $0.folder ? MousseIcons.folder : MousseIcons.file,
                       tint: MousseColor.textSecondary)
        }, found.failure)
    }

    func filesLoading(_ query: String) -> Bool { files?.query != query }

    /// What picking `row` from `view` does to `text`.
    func pick(_ row: Suggestion, text: String, view: CommandView?) -> ComposerCommandAction? {
        browsing = nil
        let inPlace: Bool
        switch view {
        case .mention: inPlace = true
        case .slash(_, _, let midMessage): inPlace = midMessage
        default: inPlace = false
        }
        if row.key.hasPrefix("file:") {
            return .edit(tokenEdit(text, replacement: "@" + row.key.dropFirst("file:".count)))
        }
        guard let item = items.first(where: { suggestionRecentKey(item: $0) == row.key }) else { return nil }
        remember(item)
        let typedSlash = slashQuery(text: text) != nil || text.lowercased().hasPrefix("/skills")
        switch item.kind {
        case .skill:
            // A skill typed mid-message goes where it was typed; one picked for the whole message leads it.
            if inPlace { return .edit(tokenEdit(text, replacement: "@" + item.name)) }
            if typedSlash { return .edit("@\(item.name) ") }
            return .edit("@\(item.name) " + text.trimmingLeadingWhitespace)
        case .command:
            if item.name == "skills" {
                browsing = typedSlash ? nil : .skills
                return typedSlash ? .edit("/skills ") : nil
            }
            if item.hint == nil { return .run(item.name) }
            return .edit("/\(item.name) " + (typedSlash ? "" : text.trimmingLeadingWhitespace))
        }
    }

    /// Drops a picked command that waits for its text, keeping what was typed after it.
    func dismissHint(_ text: String) -> String { command(text)?.argument ?? text }

    func row(_ item: MobileSuggestion) -> Suggestion {
        switch item.kind {
        case .command:
            let icon: MousseIcon
            switch item.name {
            case "new": icon = MousseIcons.plus
            case "stop": icon = MousseIcons.stop
            case "steer": icon = MousseIcons.steer
            case "skills": icon = MousseIcons.skill
            default: icon = MousseIcons.slash
            }
            return Suggestion(key: suggestionRecentKey(item: item), title: "/" + item.name,
                              detail: item.description.isEmpty ? nil : item.description, icon: icon, hint: item.hint)
        case .skill:
            let badge: String?
            switch item.scope?.lowercased() {
            case "project": badge = "Project"
            case "user", "personal", "global": badge = "Personal"
            default: badge = nil
            }
            return Suggestion(key: suggestionRecentKey(item: item), title: item.name,
                              detail: item.description.isEmpty ? nil : item.description, icon: MousseIcons.skill, badge: badge)
        }
    }
}

private extension String {
    var trimmingLeadingWhitespace: String { String(drop { $0.isWhitespace }) }
}

/// The list above a thread composer for what is typed, or the hint for a picked command. Reads the computer's list
/// again each time it opens, and the thread's files for each `@` word.
struct ComposerCommandList: View {
    @ObservedObject var commands: ComposerCommands
    @Binding var text: String
    /// Told whether anything (the list or a hint) is shown.
    var onShowing: (Bool) -> Void = { _ in }
    /// The height there is for the list where it is placed.
    var room: CGFloat? = nil
    let onAction: (ComposerCommandAction) -> Void

    var body: some View {
        let view = commands.view(text)
        // A stack rather than a Group, so its modifiers stay attached while nothing is shown.
        VStack(spacing: 0) {
            switch view {
            case nil:
                EmptyView()
            case .hint(let item):
                ComposerHint(item: commands.row(item)) { text = commands.dismissHint(text) }
            case .slash(let sections, _, _):
                let (note, tone) = commands.note(for: sections)
                ComposerSuggestions(
                    sections: sections.map { section in
                        SuggestionSection(title: title(section.group), items: section.items.map(commands.row))
                    },
                    label: "Commands and skills", loading: commands.loadingRows, note: note, noteTone: tone, room: room,
                    onPick: pick)
            case .mention(let skills, let query):
                let (files, failure) = commands.fileRows(query)
                let searching = commands.filesLoading(query)
                ComposerSuggestions(
                    sections: [SuggestionSection(title: "Skills", items: skills.map(commands.row)),
                               SuggestionSection(title: "Files", items: files)],
                    label: "Mentions", loading: searching,
                    note: failure ?? (!searching && files.isEmpty && skills.isEmpty ? "No skills or files match." : nil),
                    noteTone: failure != nil ? .danger : .neutral, room: room, onPick: pick)
            }
        }
        .task(id: isOpen(view)) { if isOpen(view) { await commands.refresh() } }
        .onAppear { onShowing(view != nil) }
        .onChange(of: view != nil) { onShowing($0) }
        .task(id: mentionWord(view)) { if let word = mentionWord(view) { await commands.searchFiles(word) } }
    }

    private func pick(_ row: Suggestion) {
        if let action = commands.pick(row, text: text, view: commands.view(text)) { onAction(action) }
    }

    private func title(_ group: MobileSuggestionGroup) -> String {
        switch group {
        case .recent: return "Recent"
        case .commands: return "Commands"
        case .skills: return "Skills"
        }
    }

    private func isOpen(_ view: CommandView?) -> Bool {
        switch view {
        case .slash, .mention: return true
        default: return false
        }
    }

    private func mentionWord(_ view: CommandView?) -> String? {
        if case .mention(_, let query) = view { return query }
        return nil
    }
}

/// The owner's other bots on a bot chat's computer, for its `@` list. A chat's own view carries only its bot, so the
/// chat opens the computer's bot list once `wanted` (the first `@` typed) and keeps `rows` (nil while it loads).
@MainActor
final class BotMentionFeed: ObservableObject {
    @Published var wanted = false
    @Published var rows: [MobileBotRow]?
}

/// A bot chat's `@` list, as desktop's: the owner's other bots on the chat's computer, names that start with what is
/// typed first. A pick writes `@Name` in the field and remembers the bot; when the message goes, each `@Name` still
/// standing becomes desktop's tag, `[@Name](mousse://bot/<id>)`.
@MainActor
final class BotMentions: ObservableObject {
    private var picked: [MobileTaggableBot] = []
    /// Closed with Escape or by leaving the field; the next keystroke opens it again.
    @Published private(set) var dismissed = false

    func typed() { if dismissed { dismissed = false } }

    func dismiss() { if !dismissed { dismissed = true } }

    /// The `@word` being typed at the caret, or nil.
    func query(_ text: String) -> String? { dismissed ? nil : mentionQuery(text: caretSplit(text).before) }

    /// The bots of `rows` to offer for `query`.
    func matches(_ query: String, in rows: [MobileBotRow]) -> [MobileTaggableBot] {
        taggableBots(bots: rows.map { MobileTaggableBot(id: $0.id, name: $0.name) }, query: query)
    }

    func pick(_ bot: MobileTaggableBot, text: String) -> String {
        picked.removeAll { $0.id == bot.id }
        picked.append(bot)
        return tokenEdit(text, replacement: botMention(name: bot.name))
    }

    /// The message as it goes: picked bots as desktop's tags.
    func expand(_ text: String) -> String { picked.isEmpty ? text : expandBotMentions(text: text, picked: picked) }

    func sent() { picked.removeAll() }
}

/// The `@` list above a bot chat's composer: each bot's face, name and what it is for.
struct BotMentionList: View {
    @ObservedObject var mentions: BotMentions
    @Binding var text: String
    @ObservedObject var feed: BotMentionFeed
    /// Told whether the list is shown.
    var onShowing: (Bool) -> Void = { _ in }
    /// The height there is for the list where it is placed.
    var room: CGFloat? = nil
    let onEdit: (String) -> Void

    var body: some View {
        let query = mentions.query(text)
        VStack(spacing: 0) {
            if let query {
                let rows = feed.rows ?? []
                let found = mentions.matches(query, in: rows)
                let byId = Dictionary(rows.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
                ComposerSuggestions(
                    sections: [SuggestionSection(title: "Bots", items: found.map { bot in
                        let row = byId[bot.id]
                        return Suggestion(key: "bot:" + bot.id, title: bot.name, detail: row?.description, icon: MousseIcons.mouse,
                                          art: row.map { AnyView(BotFace(row: $0, picture: nil, size: 36, motion: .still)) })
                    })],
                    label: "Bots to tag",
                    loading: feed.rows == nil,
                    note: feed.rows != nil && found.isEmpty ? (rows.isEmpty ? "No other bots on this computer." : "No bot matches.") : nil,
                    room: room
                ) { suggestion in
                    if let bot = found.first(where: { "bot:" + $0.id == suggestion.key }) {
                        onEdit(mentions.pick(bot, text: text))
                    }
                }
            }
        }
        .onAppear {
            onShowing(query != nil)
            if query != nil { feed.wanted = true }
        }
        .onChange(of: query != nil) { showing in
            onShowing(showing)
            if showing { feed.wanted = true }
        }
    }
}
