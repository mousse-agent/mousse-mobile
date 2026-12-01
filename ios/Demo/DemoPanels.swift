import Foundation

// Debug-only: a bot's panel from `botPanels` in fixtures/demo/demo.json (docs/phone-bot-panel.md). Times are written as
// minutes or hours from now, so the pictures read the same whenever they are taken.

private extension Dictionary where Key == String, Value == Any {
    func text(_ key: String) -> String? { self[key] as? String }
    func flag(_ key: String) -> Bool { self[key] as? Bool ?? false }
    func number(_ key: String) -> Int { (self[key] as? NSNumber)?.intValue ?? 0 }
    func object(_ key: String) -> JSON? { self[key] as? JSON }
    func objects(_ key: String) -> [JSON] { self[key] as? [JSON] ?? [] }
    func strings(_ key: String) -> [String] { self[key] as? [String] ?? [] }
}

private let isoWrite: ISO8601DateFormatter = {
    let formatter = ISO8601DateFormatter()
    formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    return formatter
}()

private func ago(minutes: Int) -> String { isoWrite.string(from: Date().addingTimeInterval(-Double(minutes) * 60)) }
private func ahead(hours: Int) -> String? { hours == 0 ? nil : isoWrite.string(from: Date().addingTimeInterval(Double(hours) * 3600)) }

/// The next time the local clock shows `clock` ("09:00").
private func next(clock: String?) -> String? {
    guard let clock else { return nil }
    let parts = clock.split(separator: ":").compactMap { Int($0) }
    guard parts.count == 2 else { return nil }
    let calendar = Calendar.current
    guard let date = calendar.nextDate(after: Date(), matching: DateComponents(hour: parts[0], minute: parts[1]), matchingPolicy: .nextTime) else { return nil }
    return isoWrite.string(from: date)
}

private func tone(_ value: String?) -> MobileWorkTone {
    switch value {
    case "working": return .working
    case "waiting": return .waiting
    case "done": return .done
    case "failed": return .failed
    default: return .idle
    }
}

final class DemoPanels: @unchecked Sendable {
    private let data: JSON
    private let folder: URL

    init(data: JSON, folder: URL) {
        self.data = data
        self.folder = folder
    }

    private func of(_ bot: String?) -> JSON? { bot.flatMap { data.object($0) } }

    func messages(_ bot: String?) -> [MobileBotMessage] {
        (of(bot)?.objects("messages") ?? []).map {
            MobileBotMessage(id: $0.text("id") ?? "", owner: $0.flag("owner"), text: $0.text("text") ?? "", placeholder: nil, media: [], sendKeys: [], card: nil,
                             reaction: $0.flag("owner") ? nil : $0.text("reaction"))
        }
    }

    func live(_ bot: String?) -> MobileBotLive? {
        guard let value = of(bot)?.object("live") else { return nil }
        return MobileBotLive(
            line: value.text("line"), browsing: value.flag("browsing"),
            error: value.text("error"), held: value.text("held"),
            work: value.objects("work").map {
                MobileBotWork(id: $0.text("id") ?? "", title: $0.text("title") ?? "", label: $0.text("label") ?? "", tone: tone($0.text("tone")),
                              detail: $0.text("detail"), startedAt: ago(minutes: $0.number("startedMinutes")), scheduled: $0.flag("scheduled"),
                              model: $0.text("model"),
                              subagents: $0.objects("subagents").map { MobileBotSubagent(title: $0.text("title") ?? "", model: $0.text("model")) })
            },
            threads: value.objects("threads").map {
                MobileBotThread(id: $0.text("id") ?? "", title: $0.text("title") ?? "", project: $0.text("project"), label: $0.text("label") ?? "",
                                tone: tone($0.text("tone")), going: $0.flag("going"), startedAt: nil, updatedAt: ago(minutes: $0.number("updatedMinutes")))
            },
            tasks: value.objects("tasks").map {
                MobileBotTask(id: $0.text("id") ?? "", text: $0.text("text") ?? "", done: $0.flag("done"), active: $0.flag("active"), note: $0.text("note"))
            },
            watchers: value.objects("watchers").map {
                MobileBotWatcher(id: $0.text("id") ?? "", title: $0.text("title") ?? "", startedAt: ago(minutes: $0.number("startedMinutes")),
                                 until: nil, lastLine: $0.text("lastLine"))
            },
            createdAt: value.text("createdAt"))
    }

    /// The bot's row as its chat stream has it: the usage of the provider it talks on, and whether it waits on you.
    func row(_ row: MobileBotRow) -> MobileBotRow {
        guard let value = of(row.id)?.object("live") else { return row }
        var row = row
        if let usage = value.object("usage") {
            let now = Int64(Date().timeIntervalSince1970 * 1000)
            row.usage = MobileTalkUsage(
                state: usage.text("state") ?? "shown", provider: usage.text("provider"),
                limits: usage.objects("bars").map {
                    MobileUsageLimit(label: $0.text("label") ?? "", left: ($0["left"] as? NSNumber)?.doubleValue ?? 0,
                                     resetsAt: now + Int64($0.number("resetsHours")) * 3_600_000)
                },
                budgetLeft: nil, accounts: nil, readAt: nil)
        }
        row.needsOwner = row.needsOwner || value.flag("needsYou")
        return row
    }

    func panel(bot: String, chat: DemoState<MobileBotView>) -> MobileBotPanel { DemoBotPanel(value: of(bot), chat: chat) }

    func browser(bot: String, fps: UInt32) -> MobileBotBrowser {
        let value = of(bot)?.object("browser")
        let frames = (value?.strings("frames") ?? []).compactMap { try? Data(contentsOf: folder.appendingPathComponent($0)) }
        return DemoBrowser(value: value, frames: frames, step: fps >= 5 ? 1.2 : 2.4)
    }
}

private final class DemoBotPanel: MobileBotPanel, @unchecked Sendable {
    let value: JSON?
    let chat: DemoState<MobileBotView>
    init(value: JSON?, chat: DemoState<MobileBotView>) { self.value = value; self.chat = chat; super.init(noHandle: NoHandle()) }
    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }

    override func details() async -> MobileBotDetails {
        try? await Task.sleep(nanoseconds: 250_000_000)
        let details = value?.object("details") ?? [:]
        return MobileBotDetails(
            loaded: true, failure: nil, reason: nil, full: details.flag("full"),
            permissions: details.objects("permissions").map {
                MobileBotPermission(id: $0.text("id") ?? "", title: $0.text("title") ?? "", note: $0.text("note"), enabled: $0["enabled"] as? Bool,
                                    mark: $0.text("mark"), inset: $0.flag("inset"), asksFirst: $0.flag("asksFirst"))
            },
            fullTrust: details["fullTrust"] as? Bool,
            schedules: details.objects("schedules").map {
                MobileBotSchedule(id: $0.text("id") ?? "", name: $0.text("name"), label: $0.text("label") ?? "", does: $0.text("does"),
                                  nextAt: next(clock: $0.text("nextClock")) ?? ahead(hours: $0.number("nextHours")), lastAt: nil, lastOutcome: nil, paused: $0.flag("paused"))
            },
            reminders: details.objects("reminders").map {
                MobileBotReminder(id: $0.text("id") ?? "", text: $0.text("text") ?? "", dueAt: ahead(hours: $0.number("dueHours")),
                                  wake: $0.text("wake"), work: false)
            },
            contextUsed: details["contextUsed"] == nil ? nil : UInt64(details.number("contextUsed")),
            contextWindow: details["contextWindow"] == nil ? nil : UInt64(details.number("contextWindow")),
            weekTurns: details["weekTurns"] == nil ? nil : UInt64(details.number("weekTurns")),
            weekInputPerTurn: details["weekInputPerTurn"] == nil ? nil : UInt64(details.number("weekInputPerTurn")),
            weekOutputPerTurn: details["weekOutputPerTurn"] == nil ? nil : UInt64(details.number("weekOutputPerTurn")),
            models: details.objects("models").map { MobileBotModelRow(level: $0.text("level") ?? "", model: $0.text("model"), detail: $0.text("detail")) },
            imagesToday: details["imagesToday"] == nil ? nil : UInt32(details.number("imagesToday")),
            imagesPerDay: details["imagesPerDay"] == nil ? nil : UInt32(details.number("imagesPerDay")))
    }

    override func children(thread: String) async -> MobileChildThreads {
        try? await Task.sleep(nanoseconds: 300_000_000)
        let rows = value?.object("children")?.objects(thread) ?? []
        return MobileChildThreads(threads: rows.map {
            MobileChildThread(id: $0.text("id") ?? "", title: $0.text("title") ?? "", label: $0.text("label") ?? "", tone: tone($0.text("tone")),
                              model: $0.text("model"), computer: $0.text("computer"), updatedAt: ago(minutes: $0.number("updatedMinutes")))
        }, failure: nil)
    }

    override func setPaused(paused: Bool) async -> MobileActionFailure? {
        try? await Task.sleep(nanoseconds: 300_000_000)
        chat.update { view in
            view.revision += 1
            view.bots = view.bots.map {
                var row = $0
                row.state = paused ? "paused" : "working"
                row.status = paused ? "Paused" : "Working on the release notes"
                return row
            }
        }
        return nil
    }

    override func stopWork(work: String) async -> MobileActionFailure? {
        try? await Task.sleep(nanoseconds: 300_000_000)
        chat.update { view in
            view.revision += 1
            view.live?.work.removeAll { $0.id == work }
        }
        return nil
    }
}

/// Plays the fixture's frames, one every 1.2 s at the full view's rate, slower in the small window.
private final class DemoBrowser: MobileBotBrowser, @unchecked Sendable {
    let value: JSON?
    let frames: [Data]
    let step: Double
    let state: DemoState<MobileBrowserView>

    init(value: JSON?, frames: [Data], step: Double) {
        self.value = value
        self.frames = frames
        self.step = step
        state = DemoState(DemoBrowser.view(value: value, frames: frames, revision: 1)) { $0.revision }
        super.init(noHandle: NoHandle())
    }
    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }

    static func view(value: JSON?, frames: [Data], revision: UInt64) -> MobileBrowserView {
        let frame = frames.isEmpty ? nil : frames[Int(revision - 1) % frames.count]
        return MobileBrowserView(
            revision: revision, state: frames.isEmpty ? .closed : .live, title: value?.text("title"), url: value?.text("url"),
            loading: false, tabs: UInt32(value?.number("tabs") ?? 0), needsYou: nil, problem: nil, stalled: nil, personHolds: false,
            frame: frame.map {
                MobileBrowserFrame(jpeg: $0, width: UInt32(value?.number("width") ?? 960), height: UInt32(value?.number("height") ?? 600), sharp: true)
            },
            failure: nil, reason: nil)
    }

    override func current() -> MobileBrowserView { state.current }
    override func next(after: UInt64) async -> MobileBrowserView {
        if state.current.revision <= after {
            try? await Task.sleep(nanoseconds: UInt64(step * 1e9))
            let next = state.current.revision + 1
            state.update { $0 = DemoBrowser.view(value: value, frames: frames, revision: next) }
        }
        return await state.next(after: after)
    }
    override func stop() {}
}
