import SwiftUI

/// The panel's sections, most useful first (docs/phone-bot-panel.md).
enum BotPanelSection: Int, CaseIterable {
    case now, browser, limits, settings, about

    var title: String {
        switch self {
        case .now: return "Now"
        case .browser: return "Browser"
        case .limits: return "Limits"
        case .settings: return "Settings"
        case .about: return "About"
        }
    }

    init?(name: String?) {
        guard let name, let match = Self.allCases.first(where: { $0.title.lowercased() == name.lowercased() }) else { return nil }
        self = match
    }
}

extension MobileWorkTone {
    var color: Color {
        switch self {
        case .working: return MousseColor.running
        case .waiting: return MousseColor.needsYou
        case .idle: return MousseColor.textMuted
        case .done: return MousseColor.success
        case .failed: return MousseColor.danger
        }
    }

    var tone: Tone {
        switch self {
        case .working: return .running
        case .waiting: return .needsYou
        case .idle: return .neutral
        case .done: return .success
        case .failed: return .danger
        }
    }
}

/// A bot's panel: what it does now, its browser, its limits, its settings and about it. Pushed from the chat's top bar
/// or by a swipe to the left on the chat; a row of Now opens its thread over it.
struct BotPanelView: View {
    let sessions: MobileSessions
    let computer: String
    let bot: MobileBotRow
    let picture: UIImage?
    @Binding var section: BotPanelSection
    let keepWatching: () -> Void
    @Environment(\.coreObjects) private var core
    @Environment(\.dismiss) private var dismiss
    @State private var state: MobileBotView?
    @State private var panel: MobileBotPanel?
    @State private var details: MobileBotDetails?
    @State private var reload = 0
    @State private var browser: BrowserShown?

    private var profile: MobileBotRow { state?.bots.first { $0.id == bot.id } ?? bot }
    private var live: MobileBotLive? { state?.live }

    var body: some View {
        VStack(spacing: 0) {
            SectionTabs(sections: BotPanelSection.allCases.map(\.title),
                        selected: Binding(get: { section.rawValue }, set: { section = BotPanelSection(rawValue: $0) ?? .now }))
                .padding(.vertical, 6)
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    switch section {
                    case .now: NowSection(computer: computer, bot: profile, live: live, activity: state?.activity, panel: panel)
                    case .browser: BrowserSection(bot: profile, live: live, shown: browser, keepWatching: keepWatching)
                    case .limits: LimitsSection(bot: profile, details: details)
                    case .settings: SettingsSection(bot: profile, details: details, panel: panel) { reload += 1 }
                    case .about: AboutSection(bot: profile, picture: picture, live: live, details: details)
                    }
                }
                .padding(.bottom, MousseTokens.space5)
            }
        }
        .background(MousseColor.canvas.ignoresSafeArea())
        .detailPanelSwipe(.closes) { dismiss() }
        .navigationTitle(profile.name)
        .navigationBarTitleDisplayMode(.inline)
        .mousseDetailBar()
        .toolbar {
            ToolbarItem(placement: .principal) {
                HStack(spacing: 10) {
                    BotFace(row: profile, picture: picture, size: MousseTokens.faceHeader)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(profile.name).font(MousseType.headline).foregroundStyle(MousseColor.text).lineLimit(1)
                        if let line = profile.status ?? live?.line {
                            Text(line).font(MousseType.caption).foregroundStyle(MousseColor.textSecondary).lineLimit(1)
                        }
                    }
                }
                .accessibilityElement(children: .combine)
                .accessibilityAddTraits(.isHeader)
            }
        }
        .opensThreadLinks(sessions: sessions, computer: computer)
        .task {
            // The chat's own watch stops while this page covers it, so the panel follows the bot itself.
            if panel == nil { panel = core.botPanel(sessions, computer: computer, bot: bot.id) }
            guard let watcher = try? core.bots(sessions, computer: computer, bot: bot.id) else { return }
            await withTaskCancellationHandler {
                var next = watcher.current()
                while !Task.isCancelled {
                    state = next
                    next = await watcher.next(after: next.revision)
                }
            } onCancel: {
                watcher.stop()
            }
        }
        .task(id: reload) {
            let panel = panel ?? core.botPanel(sessions, computer: computer, bot: bot.id)
            self.panel = panel
            details = await panel.details()
        }
        .task(id: section == .browser) {
            guard section == .browser else { browser = nil; return }
            await watchBotBrowser(core, sessions, computer: computer, bot: bot.id, watch: .full) { browser = $0 }
        }
    }
}

// MARK: - Pieces

/// One group of rows under a quiet label, on one lit surface.
private struct PanelGroup<Content: View>: View {
    let label: String?
    @ViewBuilder let content: () -> Content

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let label { SectionLabel(text: label).padding(.top, MousseTokens.space4) } else { Color.clear.frame(height: MousseTokens.space3) }
            GroupCard { content() }
        }
        .padding(.horizontal, MousseTokens.space4)
    }
}

private struct PanelNote: View {
    let text: String
    var body: some View {
        Text(text).font(MousseType.footnote).foregroundStyle(MousseColor.textMuted)
            .padding(.horizontal, MousseTokens.space4 + 4).padding(.vertical, MousseTokens.space2)
    }
}

/// A quiet line of facts under a row's title: "Working · mousse-mobile · 12m".
private struct Facts: View {
    let parts: [String?]
    var color: Color = MousseColor.textSecondary

    var body: some View {
        let words = parts.compactMap { $0 }.filter { !$0.isEmpty }
        if !words.isEmpty {
            Text(words.joined(separator: " · ")).font(MousseType.caption).foregroundStyle(color).lineLimit(2)
        }
    }
}

private struct InfoRow: View {
    let title: String
    var value: String? = nil
    var detail: String? = nil
    var valueColor: Color = MousseColor.textSecondary

    var body: some View {
        HStack(alignment: .center, spacing: MousseTokens.space3) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(MousseType.rowTitle).foregroundStyle(MousseColor.text).lineLimit(2)
                if let detail { Text(detail).font(MousseType.caption).foregroundStyle(MousseColor.textSecondary).lineLimit(3) }
            }
            Spacer(minLength: 0)
            if let value { Text(value).font(MousseType.footnote).foregroundStyle(valueColor).multilineTextAlignment(.trailing) }
        }
        .padding(.horizontal, MousseTokens.space4).padding(.vertical, 10)
        .frame(minHeight: 52)
        .accessibilityElement(children: .combine)
    }
}

private struct Notice: View {
    let text: String
    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            IconView(icon: MousseIcons.alert, size: 16, color: MousseColor.needsYou)
            Text(text).font(MousseType.footnote).foregroundStyle(MousseColor.text)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 12).padding(.vertical, 10)
        .background(MousseColor.needsYou.opacity(0.12), in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
    }
}

private let isoParse: ISO8601DateFormatter = {
    let formatter = ISO8601DateFormatter()
    formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    return formatter
}()

/// A time ahead or behind as people say it: "13:00", "Tue 09:00", "3 Dec".
func whenText(_ iso: String, now: Date = Date()) -> String {
    guard let date = isoParse.date(from: iso) ?? ISO8601DateFormatter().date(from: iso) else { return iso }
    return whenText(date, now: now)
}

/// The same for a time in Unix milliseconds.
func whenText(_ ms: Int64, now: Date = Date()) -> String {
    whenText(Date(timeIntervalSince1970: Double(ms) / 1000), now: now)
}

func whenText(_ date: Date, now: Date = Date()) -> String {
    let calendar = Calendar.current
    let formatter = DateFormatter()
    if calendar.isDate(date, inSameDayAs: now) {
        formatter.setLocalizedDateFormatFromTemplate("HH:mm")
    } else if abs(date.timeIntervalSince(now)) < 6 * 86_400 {
        formatter.setLocalizedDateFormatFromTemplate("EEE HH:mm")
    } else {
        formatter.setLocalizedDateFormatFromTemplate("d MMM")
    }
    return formatter.string(from: date)
}

private func compact(_ n: UInt64) -> String {
    if n >= 1_000_000 { return String(format: "%.1fM", Double(n) / 1e6) }
    if n >= 1_000 { return "\(n / 1_000)k" }
    return "\(n)"
}

// MARK: - Now

private struct NowSection: View {
    let computer: String
    let bot: MobileBotRow
    let live: MobileBotLive?
    let activity: String?
    let panel: MobileBotPanel?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                if bot.state == "working" || activity != nil { WorkingDots(color: MousseColor.accentText) }
                Text(activity ?? live?.line ?? bot.status ?? "Idle").font(MousseType.callout).foregroundStyle(MousseColor.text).lineLimit(3)
            }
            if let live {
                if bot.needsOwner { Notice(text: "Waiting on you in the chat") }
                if let held = live.held { Notice(text: "\(held). Continue or stop on your computer.") }
                if let error = live.error { Notice(text: error) }
            }
        }
        .padding(.horizontal, MousseTokens.space4).padding(.vertical, MousseTokens.space2)
        if let live {
            if !live.work.isEmpty {
                PanelGroup(label: "Working on") {
                    ForEach(Array(live.work.enumerated()), id: \.element.id) { index, work in
                        if index > 0 { RowHairline() }
                        WorkRow(work: work, panel: panel)
                    }
                }
            }
            let going = live.threads.filter(\.going)
            let recent = live.threads.filter { !$0.going }
            if !going.isEmpty { PanelGroup(label: "Threads it started") { ThreadTree(computer: computer, threads: going, panel: panel) } }
            if !recent.isEmpty {
                PanelGroup(label: going.isEmpty ? "Threads it started" : "Recent") { ThreadTree(computer: computer, threads: recent, panel: panel) }
            }
            if !live.tasks.isEmpty {
                PanelGroup(label: "Checklist") {
                    ForEach(live.tasks, id: \.id) { task in
                        HStack(alignment: .center, spacing: 10) {
                            ZStack {
                                Circle().fill(task.done ? MousseColor.success.opacity(0.18) : .clear)
                                if !task.done { Circle().stroke(MousseColor.lineStrong, lineWidth: 1.5) }
                                if task.done { IconView(icon: MousseIcons.check, size: 12, color: MousseColor.success) }
                                else if task.active { Circle().fill(MousseColor.running).frame(width: 6, height: 6) }
                            }
                            .frame(width: 18, height: 18)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(task.text).font(MousseType.subhead).foregroundStyle(task.done ? MousseColor.textSecondary : MousseColor.text)
                                if let note = task.note { Facts(parts: [note]) }
                            }
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, MousseTokens.space4).padding(.vertical, 8)
                        .frame(minHeight: 44)
                        .accessibilityElement(children: .combine)
                    }
                }
            }
            if !live.watchers.isEmpty {
                PanelGroup(label: "Background") {
                    ForEach(Array(live.watchers.enumerated()), id: \.element.id) { index, watcher in
                        if index > 0 { RowHairline() }
                        InfoRow(title: watcher.title, value: relativeAge(watcher.startedAt), detail: watcher.lastLine)
                    }
                }
            }
            if live.work.isEmpty && live.threads.isEmpty && live.tasks.isEmpty && live.watchers.isEmpty {
                PanelNote(text: "Nothing is going on now.")
            }
        } else {
            SkeletonRows(count: 3).padding(.horizontal, MousseTokens.space4)
        }
    }
}

private struct WorkRow: View {
    let work: MobileBotWork
    let panel: MobileBotPanel?
    @State private var stopping = false
    @State private var failure: MobileActionFailure?

    var body: some View {
        TreeRow(title: work.title, depth: 0, dot: work.tone.color) {
            Facts(parts: [work.label, work.model, work.scheduled ? "Scheduled" : nil, relativeAge(work.startedAt)])
            if let detail = work.detail { Facts(parts: [detail]) }
            if let failure { Facts(parts: [failure.reason], color: MousseColor.danger) }
        } trailing: {
            if stopping {
                Spinner(size: 16).frame(width: 44, height: 44)
            } else if let panel {
                IconButton(icon: MousseIcons.stop, label: "Stop \(work.title)") {
                    stopping = true
                    Task {
                        failure = await panel.stopWork(work: work.id)
                        stopping = false
                    }
                }
            }
        }
        ForEach(Array(work.subagents.enumerated()), id: \.offset) { _, agent in
            TreeRow(title: agent.title, depth: 1, dot: MousseColor.running.opacity(0.6)) {
                Facts(parts: ["Subagent", agent.model])
            }
        }
    }
}

private enum Children {
    case loading
    case loaded(MobileChildThreads)
}

/// Threads with their children: each row opens its thread; its arrow loads what it started, as deep as it goes.
private struct ThreadTree: View {
    let computer: String
    let threads: [MobileBotThread]
    let panel: MobileBotPanel?
    @Environment(\.openThread) private var openThread
    @State private var expanded: [String: Children] = [:]

    var body: some View {
        ForEach(Array(threads.enumerated()), id: \.element.id) { index, thread in
            if index > 0 { RowHairline() }
            TreeRow(title: thread.title, depth: 0, dot: thread.tone.color, expanded: expanded[thread.id] != nil,
                    onExpand: { toggle(thread.id) }, onOpen: open(thread.id, thread.title)) {
                Facts(parts: [thread.label, thread.project, relativeAge(thread.updatedAt)])
            } trailing: { Chevron() }
            children(of: thread.id, depth: 1)
        }
    }

    private func open(_ id: String, _ title: String) -> (() -> Void)? {
        guard let openThread else { return nil }
        return { openThread(ThreadToOpen(computer: computer, thread: id, title: title)) }
    }

    private func toggle(_ id: String) {
        if expanded[id] != nil {
            expanded[id] = nil
            return
        }
        guard let panel else { return }
        expanded[id] = .loading
        Task {
            let children = await panel.children(thread: id)
            if expanded[id] != nil { expanded[id] = .loaded(children) }
        }
    }

    private func children(of id: String, depth: Int) -> AnyView {
        switch expanded[id] {
        case nil:
            return AnyView(EmptyView())
        case .loading:
            return AnyView(HStack { Spacer(); Spinner(size: 14); Spacer() }.frame(height: 44))
        case .loaded(let loaded):
            if let failure = loaded.failure {
                return AnyView(TreeRow(title: failure.reason, depth: depth, dot: MousseColor.danger) { EmptyView() })
            }
            if loaded.threads.isEmpty {
                return AnyView(TreeRow(title: "Started nothing", depth: depth) { EmptyView() })
            }
            return AnyView(ForEach(loaded.threads, id: \.id) { child in
                TreeRow(title: child.title, depth: depth, dot: child.tone.color, expanded: expanded[child.id] != nil,
                        onExpand: { toggle(child.id) }, onOpen: open(child.id, child.title)) {
                    Facts(parts: [child.label, child.model, child.computer, relativeAge(child.updatedAt)])
                } trailing: { Chevron() }
                children(of: child.id, depth: depth + 1)
            })
        }
    }
}

// MARK: - Browser

private struct BrowserSection: View {
    let bot: MobileBotRow
    let live: MobileBotLive?
    let shown: BrowserShown?
    let keepWatching: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            content
        }
        .padding(.horizontal, MousseTokens.space4).padding(.vertical, MousseTokens.space2)
        if live?.browsing == true { PanelNote(text: "\(bot.name) is using the browser now.") }
        PanelNote(text: "Pinch to zoom. Clicking and typing in it is on your computer.")
    }

    @ViewBuilder private var content: some View {
        if let view = shown?.view, let failure = view.failure, view.frame == nil {
            StateView(icon: failure.icon, title: failure.label,
                      message: view.reason ?? (failure == .updateNeeded ? "The live view needs a newer Mousse on your computer." : "Try again in a moment."),
                      tone: failure.tone)
        } else if let shown, !(shown.view.state == .starting && shown.picture == nil) {
            let view = shown.view
            if view.state == .windowed {
                StateView(icon: MousseIcons.computer, title: "Open in a window on your computer", message: "Nothing is pictured while it is.")
            } else if view.state == .closed && shown.picture == nil {
                StateView(icon: MousseIcons.computer, title: "The browser is closed", message: "\(bot.name)'s browser opens when it browses.")
            } else {
                Text(view.title ?? "Browser").font(MousseType.headline).foregroundStyle(MousseColor.text).lineLimit(2)
                if let url = view.url { Text(url).font(MousseType.caption).foregroundStyle(MousseColor.textSecondary).lineLimit(1) }
                if let picture = shown.picture {
                    ZoomableFrame(picture: picture, label: "\(bot.name)'s browser: \(view.title ?? "page")")
                        .aspectRatio(picture.size.width / max(picture.size.height, 1), contentMode: .fit)
                        .padding(.top, 10)
                }
                Facts(parts: [
                    view.state == .closed ? "Closed · last picture"
                        : view.stalled ?? (view.personHolds ? "You're using it on your computer" : view.loading ? "Loading…" : "Live · view only"),
                    view.tabs > 1 ? "\(view.tabs) tabs" : nil,
                ])
                .padding(.top, 8)
                ForEach([view.needsYou, view.problem].compactMap { $0 }, id: \.self) { line in
                    Notice(text: line).padding(.top, 8)
                }
                Button("Keep watching over the chat", action: keepWatching)
                    .buttonStyle(MousseButtonStyle(full: true))
                    .padding(.top, 12)
            }
        } else {
            HStack { Spacer(); Spinner(size: 22, color: MousseColor.accent); Spacer() }.frame(height: 200)
        }
    }
}

// MARK: - Limits

private struct LimitsSection: View {
    let bot: MobileBotRow
    let details: MobileBotDetails?

    var body: some View {
        let usage = bot.usage
        PanelGroup(label: usage?.provider.map { "Usage left · \(providerName($0))" } ?? "Usage left") {
            if let usage {
                switch usage.state {
                case "reading": InfoRow(title: "Reading usage…")
                case "no_info": InfoRow(title: "No usage to show", detail: "The provider doesn't report it.")
                case "read_failed": InfoRow(title: "Couldn't read usage", detail: "On the computer, the last read failed.")
                case "no_model": InfoRow(title: "No model", detail: "It talks on no model offered there now.")
                default:
                    if usage.limits.isEmpty && usage.budgetLeft == nil {
                        InfoRow(title: "No usage to show")
                    } else {
                        ForEach(Array(usage.limits.enumerated()), id: \.offset) { index, limit in
                            if index > 0 { RowHairline() }
                            UsageBar(label: limit.label, share: Int(limit.left.rounded()),
                                     detail: limit.resetsAt.map { "Resets \(whenText($0))" })
                        }
                        if let budget = usage.budgetLeft {
                            if !usage.limits.isEmpty { RowHairline() }
                            UsageBar(label: "Spend budget", share: Int(budget.rounded()))
                        }
                    }
                }
            } else {
                InfoRow(title: "Usage", value: "On your computer", detail: "This computer doesn't send usage to phones yet.")
            }
        }
        if let used = details?.contextUsed, let window = details?.contextWindow, window > 0 {
            PanelGroup(label: "Chat context") {
                UsageBar(label: "Context used", share: Int(Double(used) / Double(window) * 100),
                         detail: "\(compact(used)) of \(compact(window)) tokens", word: "used", rising: true)
            }
        }
        if let today = details?.imagesToday, let perDay = details?.imagesPerDay, perDay > 0 {
            PanelGroup(label: "Pictures") {
                UsageBar(label: "Made today", share: Int(Double(today) / Double(perDay) * 100),
                         detail: "\(today) of \(perDay) a day", word: "used", rising: true)
            }
        }
        if let turns = details?.weekTurns {
            PanelGroup(label: "Last 7 days") {
                InfoRow(title: "Chat turns", value: "\(turns)")
                if let input = details?.weekInputPerTurn { RowHairline(); InfoRow(title: "Tokens in, per turn", value: compact(input)) }
                if let output = details?.weekOutputPerTurn { RowHairline(); InfoRow(title: "Tokens out, per turn", value: compact(output)) }
            }
        }
        if details == nil { SkeletonRows(count: 2).padding(.horizontal, MousseTokens.space4) }
    }

    private func providerName(_ id: String) -> String {
        let lower = id.lowercased()
        if lower.contains("claude") || lower.contains("anthropic") { return "Claude" }
        if lower.contains("codex") || lower.contains("openai") { return "OpenAI" }
        if lower.contains("gemini") || lower.contains("google") { return "Gemini" }
        return id
    }
}

// MARK: - Settings

private struct SettingsSection: View {
    let bot: MobileBotRow
    let details: MobileBotDetails?
    let panel: MobileBotPanel?
    let changed: () -> Void

    var body: some View {
        if let details {
            if let failure = details.failure {
                StateView(icon: failure.icon, title: failure.label, message: details.reason, tone: failure.tone)
            } else {
                PanelGroup(label: "Runs on") {
                    if details.models.isEmpty {
                        InfoRow(title: "Models", value: details.full ? "On your computer" : "Needs Full access",
                                detail: details.full ? nil : "Give this phone Full access to bots in Settings, Devices on your computer to see them here.")
                    } else {
                        ForEach(Array(details.models.enumerated()), id: \.offset) { index, row in
                            if index > 0 { RowHairline() }
                            InfoRow(title: row.level, value: row.model ?? "—", detail: row.detail)
                        }
                    }
                }
                PanelGroup(label: "Can use") {
                    if let trust = details.fullTrust {
                        InfoRow(title: "Allow everything", value: trust ? "On" : "Off", valueColor: trust ? MousseColor.warning : MousseColor.textSecondary)
                        if !details.permissions.isEmpty { RowHairline() }
                    }
                    if details.permissions.isEmpty && details.fullTrust == nil {
                        InfoRow(title: "Nothing extra", detail: "Only what every bot may use.")
                    }
                    ForEach(Array(details.permissions.enumerated()), id: \.element.id) { index, permission in
                        if index > 0 { RowHairline() }
                        let notes = [permission.note, permission.asksFirst ? "Asks first" : nil].compactMap { $0 }.filter { !$0.isEmpty }
                        InfoRow(title: permission.title,
                                value: permission.mark ?? permission.enabled.map { $0 ? "On" : "Off" },
                                detail: notes.isEmpty ? nil : notes.joined(separator: " · "),
                                valueColor: permission.mark != nil ? MousseColor.warning : MousseColor.textSecondary)
                            .padding(.leading, permission.inset ? MousseTokens.space4 : 0)
                    }
                }
                PauseRow(bot: bot, full: details.full, panel: panel, changed: changed)
                PanelNote(text: "Models, what it can use, schedules, memory and devices change on your computer.")
            }
        } else {
            SkeletonRows(count: 4).padding(.horizontal, MousseTokens.space4)
        }
    }
}

private struct PauseRow: View {
    let bot: MobileBotRow
    let full: Bool
    let panel: MobileBotPanel?
    let changed: () -> Void
    @State private var sending = false
    @State private var failure: MobileActionFailure?

    var body: some View {
        let paused = bot.state == "paused"
        VStack(alignment: .leading, spacing: 6) {
            Button(paused ? "Resume \(bot.name)" : "Pause \(bot.name)") {
                guard let panel else { return }
                sending = true
                Task {
                    failure = await panel.setPaused(paused: !paused)
                    sending = false
                    if failure == nil { changed() }
                }
            }
            .buttonStyle(MousseButtonStyle(full: true))
            .disabled(!full || sending)
            Text(failure?.reason ?? (!full ? "Pausing needs Full access for this phone on your computer."
                    : paused ? "Its schedules, wake-ups and background commands are stopped. Chat still works."
                    : "Stops its schedules, wake-ups and background commands. Chat still works."))
                .font(MousseType.footnote)
                .foregroundStyle(failure != nil ? MousseColor.danger : MousseColor.textMuted)
                .padding(.horizontal, 4)
        }
        .padding(MousseTokens.space4)
    }
}

// MARK: - About

private struct AboutSection: View {
    let bot: MobileBotRow
    let picture: UIImage?
    let live: MobileBotLive?
    let details: MobileBotDetails?

    var body: some View {
        VStack(spacing: 0) {
            BotFace(row: bot, picture: picture, size: MousseTokens.faceHero * 1.25, label: bot.name)
            Text(bot.name).font(MousseType.title).foregroundStyle(MousseColor.text).padding(.top, 12)
            if let description = bot.description {
                Text(description).font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
                    .multilineTextAlignment(.center).padding(.top, 6).padding(.horizontal, MousseTokens.space6)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, MousseTokens.space5)
        let schedules = details?.schedules ?? []
        let reminders = details?.reminders ?? []
        if !schedules.isEmpty {
            PanelGroup(label: "Schedules") {
                ForEach(Array(schedules.enumerated()), id: \.element.id) { index, run in
                    if index > 0 { RowHairline() }
                    let detail = [run.name != nil ? run.label : nil, run.does].compactMap { $0 }
                    InfoRow(title: run.name ?? run.label, value: run.paused ? "Paused" : run.nextAt.map { whenText($0) },
                            detail: detail.isEmpty ? nil : detail.joined(separator: " · "))
                }
            }
        }
        if !reminders.isEmpty {
            PanelGroup(label: "Reminders") {
                ForEach(Array(reminders.enumerated()), id: \.element.id) { index, reminder in
                    if index > 0 { RowHairline() }
                    InfoRow(title: reminder.text.isEmpty ? "Wake up" : reminder.text, value: reminder.dueAt.map { whenText($0) },
                            detail: reminder.wake.map { "Or \($0)" })
                }
            }
        }
        PanelGroup(label: nil) {
            InfoRow(title: "Files", value: "On your computer", detail: "The phone can't list a bot's files yet.")
            if let made = live?.createdAt {
                RowHairline()
                InfoRow(title: "Made", value: whenText(made))
            }
        }
        if details == nil { SkeletonRows(count: 2).padding(.horizontal, MousseTokens.space4) }
    }
}

private struct BotPanelStartKey: EnvironmentKey {
    static let defaultValue: String? = nil
}

extension EnvironmentValues {
    /// Debug demo mode only: where a bot chat's panel starts (a section's name, or `mini` for the browser's small window).
    var botPanelStart: String? {
        get { self[BotPanelStartKey.self] }
        set { self[BotPanelStartKey.self] = newValue }
    }
}
