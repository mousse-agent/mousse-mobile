import Foundation

/// Demo mode's home: fixtures/demo/demo.json's `home` records (desktop's own shapes) merged by the core's real merge
/// (`mobileHomePreview`). Pins, archives, read marks and new threads change the records and merge again.
final class DemoHome: MobileHome, @unchecked Sendable {
    private let lock = NSLock()
    private var records: JSON
    private let usageFixture: JSON?
    private var state: DemoState<MobileHomeView>!
    private var created = 0

    init(fixture: JSON, usage: JSON?) {
        records = Self.relative(fixture) as? JSON ?? [:]
        usageFixture = usage
        super.init(noHandle: NoHandle())
        state = DemoState(merge(1)) { $0.revision }
    }

    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }

    private func merge(_ revision: UInt64) -> MobileHomeView {
        lock.lock()
        let text = String(data: (try? JSONSerialization.data(withJSONObject: records)) ?? Data(), encoding: .utf8) ?? "{}"
        lock.unlock()
        var view = mobileHomePreview(fixture: text)
        view.revision = revision
        return view
    }

    private func publish() {
        let next = merge(state.current.revision + 1)
        state.update { $0 = next }
    }

    /// Changes one computer's `lists` record.
    private func lists(_ computer: String, _ change: (inout JSON) -> Void) {
        lock.lock(); defer { lock.unlock() }
        var computers = records["computers"] as? [JSON] ?? []
        for index in computers.indices where computers[index]["id"] as? String == computer {
            var lists = computers[index]["lists"] as? JSON ?? [:]
            change(&lists)
            computers[index]["lists"] = lists
        }
        records["computers"] = computers
    }

    /// Changes one thread record on its computer.
    private func thread(_ computer: String, _ id: String, _ change: @escaping (inout JSON) -> Void) {
        lists(computer) { lists in
            var threads = lists["threads"] as? [JSON] ?? []
            for index in threads.indices where threads[index]["id"] as? String == id { change(&threads[index]) }
            lists["threads"] = threads
        }
    }

    override func current() -> MobileHomeView { state.current }
    override func next(after: UInt64) async -> MobileHomeView { await state.next(after: after) }
    override func refresh() {}
    override func stop() {}
    override func face(computer: String, bot: String) async -> Data? { nil }

    override func setPinned(computer: String, thread: String, pinned: Bool) async -> MobileActionFailure? {
        try? await Task.sleep(nanoseconds: 150_000_000)
        self.thread(computer, thread) { $0["pinnedAt"] = pinned ? Self.iso(0) : NSNull() }
        publish()
        return nil
    }

    override func setArchived(computer: String, thread: String, archived: Bool, force: Bool) async -> MobileActionFailure? {
        try? await Task.sleep(nanoseconds: 150_000_000)
        self.thread(computer, thread) { $0["archivedAt"] = archived ? Self.iso(0) : NSNull() }
        if archived {
            lists(computer) { lists in
                var status = lists["status"] as? JSON ?? [:]
                status.removeValue(forKey: thread)
                lists["status"] = status
            }
        }
        publish()
        return nil
    }

    override func markSeen(computer: String, thread: String) async -> MobileActionFailure? {
        lists(computer) { lists in
            guard var status = lists["status"] as? JSON, (status[thread] as? JSON)?["state"] as? String == "completed" else { return }
            status.removeValue(forKey: thread)
            lists["status"] = status
        }
        publish()
        return nil
    }

    override func startThread(computer: String, projectId: String?) async -> MobileThreadStartResult {
        try? await Task.sleep(nanoseconds: 400_000_000)
        let id = nextId()
        var row: JSON = ["id": id, "name": "New thread", "updatedAt": Self.iso(0), "startedAt": Self.iso(0)]
        if let projectId { row["projectId"] = projectId }
        var key: String?
        lists(computer) { lists in
            lists["threads"] = (lists["threads"] as? [JSON] ?? []) + [row]
            key = (lists["projects"] as? [JSON])?.first { $0["id"] as? String == projectId }?["name"] as? String
        }
        used(computer, project: key?.lowercased())
        publish()
        return MobileThreadStartResult(thread: MobileThreadRow(id: id, title: "New thread", project: nil, activity: nil, updatedAt: nil),
                                       failure: nil)
    }

    private func nextId() -> String {
        lock.lock(); defer { lock.unlock() }
        created += 1
        return "t-new-\(created)"
    }

    /// The core's recents: the computer last started on, and per project.
    private func used(_ computer: String, project key: String?) {
        lock.lock(); defer { lock.unlock() }
        var recents = records["recents"] as? JSON ?? [:]
        recents["last"] = computer
        if let key {
            let earlier = (recents["projects"] as? [[String]] ?? []).filter { $0.first != key }
            recents["projects"] = [[key, computer]] + earlier
        }
        records["recents"] = recents
    }

    override func savedUsage() -> MobileUsageView? { nil }

    override func usage() async -> MobileUsageView {
        try? await Task.sleep(nanoseconds: 500_000_000)
        guard let usageFixture, let bytes = try? JSONSerialization.data(withJSONObject: Self.relative(usageFixture)),
              let text = String(data: bytes, encoding: .utf8) else {
            return MobileUsageView(providers: [], silent: [], readAt: 0)
        }
        return mobileUsagePreview(fixture: text)
    }

    /// `@-5m`, `@+2h`, `@-3d` in the fixture are times relative to now, so ages and resets read the same every run.
    static func relative(_ value: Any) -> Any {
        switch value {
        case let object as JSON: return object.mapValues(relative)
        case let array as [Any]: return array.map(relative)
        case let text as String:
            guard text.hasPrefix("@"), let unit = text.last, let amount = Int(text.dropFirst().dropLast()) else { return text }
            let scale: Int
            switch unit {
            case "m": scale = 60_000
            case "h": scale = 3_600_000
            case "d": scale = 86_400_000
            default: return text
            }
            return iso(Int64(amount * scale))
        default: return value
        }
    }

    private static let format: ISO8601DateFormatter = {
        let format = ISO8601DateFormatter()
        format.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return format
    }()

    static func iso(_ offsetMs: Int64) -> String {
        format.string(from: Date().addingTimeInterval(TimeInterval(offsetMs) / 1000))
    }

    static func reach(_ fixture: JSON?, computer: String) -> [MobileReach] {
        (fixture?[computer] as? [JSON] ?? []).map {
            MobileReach(kind: $0["kind"] as? String ?? "", host: $0["host"] as? String ?? "", last: $0["last"] as? Bool ?? false)
        }
    }
}
