import SwiftUI

/// What the composer does with a picked row or a typed command.
enum ComposerCommandAction {
    /// Run a command now: `stop` or `new`.
    case run(String)
    /// Put this in the field and keep typing.
    case edit(String)
}

/// What a thread composer's list shows.
enum CommandView {
    case slash([MobileSuggestionSection], query: String)
    case mention([MobileSuggestion], query: String)
    case hint(MobileSuggestion)
}

/// A thread composer's `/` and `@` lists, as desktop's: the commands and skills the thread's computer offers
/// (`composer.options`), kept per thread so they open at once and read again in the background, recent picks first, and
/// the thread's files for `@`. The phone runs the commands itself through its own calls, as desktop's window does; a
/// picked skill is written `@name` and goes with the message as its skill.
@MainActor
final class ComposerCommands: ObservableObject {
    let controls: MobileThreadActions
    let computer: String
    let canStartThread: Bool
    @Published private(set) var items: [MobileSuggestion]
    @Published private var loading = false
    @Published private var failure: String?
    @Published private var files: MobileFileMatches?
    /// Opened with the `/` button rather than by typing: every command and skill, or only the skills.
    @Published private(set) var browsing: MobileSuggestionGroup?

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

    func toggleBrowsing() { browsing = browsing == nil ? .commands : nil }

    /// Typing closes a list the button opened.
    func typed() { if browsing != nil { browsing = nil } }

    /// The command a message is, for the composer to run instead of sending; unknown `/words` send as written.
    func command(_ text: String) -> MobileSlashCommand? { slashCommand(text: text, items: offered) }

    /// A message's `@skill` token: the skill to send it with, and the text without it.
    func skill(in text: String) -> MobileSkillToken? { takeSkillToken(text: text, skills: items) }

    /// What the list shows for the field: a `/` word, `/skills …`, an `@` word, or the button's list.
    func view(_ text: String) -> CommandView? {
        let skills = offered.filter { $0.kind == .skill }
        if browsing == .skills { return .slash(slashSections(items: skills, query: "", recent: recent), query: "") }
        if browsing != nil { return .slash(slashSections(items: offered, query: "", recent: recent), query: "") }
        if let filter = skillsFilter(text), !skills.isEmpty {
            return .slash(slashSections(items: skills, query: filter, recent: recent), query: filter)
        }
        if let query = slashQuery(text: text) { return .slash(slashSections(items: offered, query: query, recent: recent), query: query) }
        if let query = mentionQuery(text: text) { return .mention(mentionSkills(skills: skills, query: query), query: query) }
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

    /// What picking `row` does to `text`.
    func pick(_ row: Suggestion, text: String) -> ComposerCommandAction? {
        browsing = nil
        if row.key.hasPrefix("file:") {
            return .edit(replaceTrailingToken(text: text, replacement: "@" + row.key.dropFirst("file:".count)))
        }
        guard let item = items.first(where: { suggestionRecentKey(item: $0) == row.key }) else { return nil }
        remember(item)
        let typedSlash = slashQuery(text: text) != nil || text.lowercased().hasPrefix("/skills")
        switch item.kind {
        case .skill:
            if mentionQuery(text: text) != nil && !typedSlash {
                return .edit(replaceTrailingToken(text: text, replacement: "@" + item.name))
            }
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
            case .slash(let sections, _):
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
        if let action = commands.pick(row, text: text) { onAction(action) }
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

/// The `/` button of the composer's control row.
struct ComposerCommandButton: View {
    @ObservedObject var commands: ComposerCommands
    let enabled: Bool

    var body: some View {
        ComposerListButton(icon: MousseIcons.slash, label: "Commands and skills", open: commands.browsing != nil,
                           enabled: enabled) { commands.toggleBrowsing() }
    }
}
