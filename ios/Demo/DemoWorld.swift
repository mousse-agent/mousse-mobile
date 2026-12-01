import Foundation

// Debug-only demo data: serves fixtures/demo/demo.json through fake core objects, so every screen
// renders and reacts without a paired computer. Compiled only into demo simulator builds
// (MOUSSE_IOS_DEMO=1 scripts/build-ios.sh --debug-simulator).

typealias JSON = [String: Any]

private extension Dictionary where Key == String, Value == Any {
    func text(_ key: String) -> String? { self[key] as? String }
    func flag(_ key: String, _ fallback: Bool = false) -> Bool { self[key] as? Bool ?? fallback }
    func object(_ key: String) -> JSON? { self[key] as? JSON }
    func objects(_ key: String) -> [JSON] { self[key] as? [JSON] ?? [] }
    func strings(_ key: String) -> [String] { self[key] as? [String] ?? [] }
}

/// A value with a revision that async readers wait on, like the core's watchers.
final class DemoState<Value>: @unchecked Sendable {
    private let lock = NSLock()
    private var value: Value
    private var waiters: [(UInt64, CheckedContinuation<Value, Never>)] = []
    private let revision: (Value) -> UInt64

    init(_ value: Value, revision: @escaping (Value) -> UInt64) {
        self.value = value
        self.revision = revision
    }

    var current: Value {
        lock.lock(); defer { lock.unlock() }
        return value
    }

    func update(_ change: (inout Value) -> Void) {
        lock.lock()
        change(&value)
        let now = value
        let ready = waiters.filter { $0.0 < revision(now) }
        waiters.removeAll { $0.0 < revision(now) }
        lock.unlock()
        ready.forEach { $0.1.resume(returning: now) }
    }

    func next(after: UInt64) async -> Value {
        await withCheckedContinuation { continuation in
            lock.lock()
            if revision(value) > after {
                let now = value
                lock.unlock()
                continuation.resume(returning: now)
            } else {
                waiters.append((after, continuation))
                lock.unlock()
            }
        }
    }
}

/// Never resumes: stands in for a watcher whose value does not change.
func demoForever<T>() async -> T {
    await withCheckedContinuation { (_: CheckedContinuation<T, Never>) in }
}

final class DemoWorld: @unchecked Sendable {
    private let data: JSON
    private let folder: URL
    let computers: [ComputerStatus]
    private var conversations: [String: DemoState<MobileConversation>] = [:]
    private var chats: [String: DemoState<MobileBotView>] = [:]
    private let lock = NSLock()
    lazy var sessions: MobileSessions = DemoSessions(world: self)
    lazy var core: CoreObjects = DemoCore(world: self)
    var linkPeeks: JSON { data.object("linkPeeks") ?? [:] }
    lazy var panels = DemoPanels(data: data.object("botPanels") ?? [:], folder: folder)
    lazy var home = DemoHome(fixture: computers.isEmpty ? ["computers": [Any]()] : data.object("home") ?? [:], usage: data.object("usage"))

    init?(empty: Bool) {
        guard let folder = Bundle.main.resourceURL?.appendingPathComponent("demo"),
              let bytes = try? Data(contentsOf: folder.appendingPathComponent("demo.json")),
              let data = try? JSONSerialization.jsonObject(with: bytes) as? JSON else { return nil }
        self.data = data
        self.folder = folder
        computers = empty ? [] : data.objects("computers").map {
            ComputerStatus(identity: $0.text("id") ?? "", name: $0.text("name") ?? "", kind: Self.computerKind($0.text("status")))
        }
    }

    /// What a demo chat takes besides pictures: a bot's chat takes any file, as desktop's does; a thread takes what its
    /// computer lists under `filePolicies` in demo.json, and nothing on a computer not listed there.
    func filePolicy(_ computer: String, bot: Bool) -> MobileFilePolicy {
        if bot { return MobileFilePolicy(accepted: true, maxFiles: 10, maxBytes: 25 * 1024 * 1024, extensions: [], pictures: true, note: nil, failure: nil) }
        guard let entry = data.object("filePolicies")?.object(computer) else {
            return MobileFilePolicy(accepted: false, maxFiles: 0, maxBytes: 0, extensions: [], pictures: false,
                                    note: "Your computer doesn’t accept files from phones yet.", failure: nil)
        }
        return MobileFilePolicy(accepted: true, maxFiles: UInt32(entry["maxFiles"] as? Int ?? 0),
                                maxBytes: UInt64(entry["maxBytes"] as? Int ?? 0), extensions: entry.strings("extensions"), pictures: false, note: nil, failure: nil)
    }

    func threadList(_ computer: String) -> MobileThreadList {
        guard let list = data.object("threadLists")?.object(computer) else {
            return MobileThreadList(revision: 1, loaded: true, modelRevision: "m1", threads: [], failure: nil, reason: nil)
        }
        return MobileThreadList(
            revision: 1, loaded: list.flag("loaded", true), modelRevision: "m1",
            threads: list.objects("threads").map {
                MobileThreadRow(id: $0.text("id") ?? "", title: $0.text("title") ?? "", project: $0.text("project"), activity: $0.text("activity"),
                                updatedAt: $0.text("updatedAt"))
            },
            failure: list.text("failure").map(Self.failureKind), reason: list.text("reason"))
    }

    /// A message a demo thread shows on its way (`sending` in demo.json), with its pictures copied to this phone as the
    /// core keeps them, so the bubble shows them from the phone.
    func sending(_ thread: String) -> [MobileOutgoing] {
        guard let entry = data.object("conversations")?.object(thread)?.object("sending") else { return [] }
        let shown = FileManager.default.temporaryDirectory.appendingPathComponent("demo-shown/\(thread)")
        try? FileManager.default.createDirectory(at: shown, withIntermediateDirectories: true)
        let pictures = entry.strings("pictures").enumerated().compactMap { index, name -> String? in
            let target = shown.appendingPathComponent(String(index))
            guard let bytes = try? Data(contentsOf: folder.appendingPathComponent(name)), (try? bytes.write(to: target)) != nil else { return nil }
            return target.path
        }
        let key = "demo-sending-\(thread)"
        return [MobileOutgoing(id: key, text: entry.text("text") ?? "", photos: UInt32(pictures.count), files: 0, pictures: pictures,
                               status: .sending, keys: [key], beforeDispatch: nil)]
    }

    func threadTitle(_ id: String) -> String {
        let view = home.current()
        if let row = (view.threads + view.archived).first(where: { $0.id == id }) { return row.title }
        for computer in (data.object("threadLists") ?? [:]).keys {
            if let row = threadList(computer).threads.first(where: { $0.id == id }) { return row.title }
        }
        return "Thread"
    }

    func botName(_ computer: String, id: String) -> String {
        botView(computer, bot: nil).bots.first { $0.id == id }?.name
            ?? home.current().bots.first { $0.computer == computer && $0.bot.id == id }?.bot.name ?? ""
    }

    func reach(_ computer: String) -> [MobileReach] { DemoHome.reach(data.object("reach"), computer: computer) }

    func conversation(_ thread: String) -> DemoState<MobileConversation> {
        lock.lock(); defer { lock.unlock() }
        if let state = conversations[thread] { return state }
        let value = data.object("conversations")?.object(thread) ?? ["loaded": true]
        let state = DemoState(MobileConversation(
            revision: 1, loaded: value.flag("loaded", true),
            messages: value.objects("messages").map(Self.message),
            working: value.flag("working"), runId: value.text("runId"),
            requests: value.objects("requests").map(Self.request),
            settingsRevision: 1, model: value.object("model").map {
                MobileModelSelection(id: $0.text("id") ?? "", provider: $0.text("provider"), instance: nil, effort: $0.text("effort"))
            }, access: nil,
            hasEarlier: value.flag("hasEarlier"), viewingHistory: false,
            failure: value.text("failure").map(Self.failureKind), reason: value.text("reason")
        )) { $0.revision }
        conversations[thread] = state
        return state
    }

    func botView(_ computer: String, bot: String?) -> MobileBotView {
        let value = data.object("bots")?.object(computer) ?? ["loaded": true]
        let bots = value.objects("bots").map {
            MobileBotRow(id: $0.text("id") ?? "", name: $0.text("name") ?? "",
                         colour: UInt32(($0.text("colour") ?? "#FF5245").dropFirst(), radix: 16) ?? 0xFF5245,
                         appearance: $0.text("appearance") ?? "", faceLayers: $0.strings("faceLayers"),
                         description: $0.text("description"), status: $0.text("status"), state: $0.text("state"),
                         lastOutcome: $0.text("lastOutcome"), faceDrawn: $0.flag("faceDrawn"))
        }.map { panels.row($0) }
        let chat = bot.flatMap { data.object("botChats")?.object($0) } ?? [:]
        return MobileBotView(
            revision: 1, loaded: value.flag("loaded", true), canSend: value.flag("canSend"), canAttach: value.flag("canAttach"),
            bots: bot.map { id in bots.filter { $0.id == id } } ?? bots,
            messages: chat.objects("messages").map {
                MobileBotMessage(id: $0.text("id") ?? "", owner: $0.flag("owner"), text: $0.text("text") ?? "",
                                 placeholder: $0.text("placeholder"), media: Self.media($0.objects("media")), sendKeys: [],
                                 card: Self.card($0.object("card")),
                                 replyTo: $0.object("replyTo").map {
                                     MobileBotQuote(id: $0.text("id") ?? "", owner: $0.text("author") == "owner", text: $0.text("text") ?? "",
                                                    gone: $0.flag("gone"))
                                 },
                                 reaction: $0.flag("owner") ? nil : $0.text("reaction"),
                                 // Cards and applets in desktop's shapes, read by the core's own parsers.
                                 cards: mobileShowCards(messageJson: Self.encoded($0)), applets: mobileBotApplets(messageJson: Self.encoded($0)))
            } + panels.messages(bot),
            reply: nil, activity: chat.text("activity"), live: bot.flatMap { panels.live($0) }, failure: nil, reason: nil,
            canReact: bot != nil && value.flag("canReact"))
    }

    func chat(_ computer: String, bot: String?) -> DemoState<MobileBotView> {
        lock.lock(); defer { lock.unlock() }
        let key = "\(computer)/\(bot ?? "")"
        if let state = chats[key] { return state }
        let state = DemoState(botView(computer, bot: bot)) { $0.revision }
        chats[key] = state
        return state
    }

    func models() -> MobileModels {
        let value = data.object("models") ?? [:]
        let fallback = value.object("defaultModel") ?? [:]
        return MobileModels(
            revision: "m1",
            choices: value.objects("choices").map {
                MobileModel(id: $0.text("id") ?? "", label: $0.text("label") ?? "", provider: $0.text("provider") ?? "",
                            providerLabel: $0.text("providerLabel") ?? "", instance: nil, efforts: $0.strings("efforts"),
                            defaultEffort: $0.text("defaultEffort"))
            },
            canSetModel: value.flag("canSetModel"),
            defaultModel: MobileModelSelection(id: fallback.text("id") ?? "", provider: fallback.text("provider"), instance: nil, effort: fallback.text("effort")),
            defaultAccess: value.text("defaultAccess"), accessChoices: value.strings("accessChoices"), failure: nil)
    }

    func projects() -> MobileProjectChoices {
        MobileProjectChoices(projects: data.objects("projects").map {
            MobileProjectChoice(id: $0.text("id") ?? "", name: $0.text("name") ?? "")
        }, failure: nil)
    }

    func fullText(thread: String, message: String) -> String? {
        data.object("conversations")?.object(thread)?.object("fullTexts")?.text(message)
    }

    func image(_ name: String) -> Data? {
        guard let file = data.object("images")?.text(name) else { return nil }
        return try? Data(contentsOf: folder.appendingPathComponent(file))
    }

    /// A fixture picture by where the message names it; anything else reads as missing, as a gone file does.
    func picture(_ item: MobileMedia) async -> MobileImage {
        try? await Task.sleep(nanoseconds: 400_000_000)
        for name in [item.path, item.source, item.name].compactMap({ $0 }) {
            if let bytes = image(name) { return MobileImage(bytes: bytes, reason: nil) }
        }
        return MobileImage(bytes: Data(), reason: "File not found")
    }

    func botFile(_ path: String?) -> MobileFileInfo {
        guard let path, let file = data.object("botFiles")?.object(path) else {
            return MobileFileInfo(size: 0, mime: "", reason: "File not found")
        }
        return MobileFileInfo(size: (file["size"] as? NSNumber)?.uint64Value ?? 0, mime: file.text("mime") ?? "", reason: nil)
    }

    static func media(_ list: [JSON]) -> [MobileMedia] {
        list.map {
            let kinds: [String: MobileMediaKind] = ["file": .file, "link": .link]
            let kind = kinds[$0.text("kind") ?? ""] ?? .picture
            return MobileMedia(kind: kind, name: $0.text("name") ?? "", index: ($0["index"] as? Int).map(UInt32.init),
                               source: $0.text("source"), path: $0.text("path"), url: $0.text("url"), mime: $0.text("mime"),
                               size: ($0["size"] as? NSNumber)?.uint64Value, note: $0.text("note"))
        }
    }

    func files(_ path: String) -> [WorkspaceEntry]? {
        (data.object("files")?[path] as? [JSON])?.map {
            WorkspaceEntry(name: $0.text("name") ?? "", path: $0.text("path") ?? "", directory: $0.flag("directory"))
        }
    }

    func preview(_ path: String) -> String? { data.object("previews")?.text(path) }

    /// The demo's `composer.options` commands and skills, read by the core's own parser.
    func suggestions() -> [MobileSuggestion] {
        guard let options = data.object("composerOptions"),
              let bytes = try? JSONSerialization.data(withJSONObject: options),
              let json = String(data: bytes, encoding: .utf8) else { return [] }
        return suggestionsFromOptions(json: json)
    }

    func searchFiles(_ query: String) -> [MobileFileMatch] {
        let groups = (data.object("files") ?? [:]).values.compactMap { $0 as? [JSON] }
        let all = groups.flatMap { $0 }.map { MobileFileMatch(path: $0.text("path") ?? "", folder: $0.flag("directory")) }
        return Array(all.filter { query.isEmpty || $0.path.localizedCaseInsensitiveContains(query) }
            .sorted { $0.path < $1.path }.prefix(20))
    }

    static func message(_ value: JSON) -> MobileMessage {
        // A `raw` row is stored as the computer stores it and read by the core, as a real thread reads it.
        if let raw = value.object("raw"), let bytes = try? JSONSerialization.data(withJSONObject: raw),
           let json = String(data: bytes, encoding: .utf8), let row = readThreadRow(json: json) {
            return row
        }
        return MobileMessage(id: value.text("id") ?? "", role: value.text("role") ?? "assistant", step: value.text("step"),
                      text: value.text("text") ?? "", attachments: false, shortened: value.flag("shortened"),
                      media: media(value.objects("media")),
                      hidden: false, sendKeys: [], outcome: Self.outcome(value.text("outcome")), applets: [])
    }

    /// A fixture record as JSON text, for the core's own parsers.
    static func encoded(_ value: JSON) -> String {
        (try? JSONSerialization.data(withJSONObject: value)).flatMap { String(data: $0, encoding: .utf8) } ?? "{}"
    }

    /// An applet's source record from `applets` in demo.json, as JSON text; nil when the demo has none for it.
    func appletSource(_ applet: String) -> String? {
        data.object("applets")?.object(applet)?.object("source").map(Self.encoded)
    }

    static func outcome(_ value: String?) -> MobileTurnEnd? {
        switch value {
        case "stopped": .stopped
        case "interrupted": .interrupted
        case "failed": .failed
        default: nil
        }
    }

    static func card(_ value: JSON?) -> MobileBotCard? {
        guard let value else { return nil }
        let kind: MobileBotCardKind = switch value.text("kind") {
        case "question": .question
        case "action": .action
        default: .ask
        }
        return MobileBotCard(
            kind: kind, id: value.text("id") ?? "", seq: 1, title: value.text("title") ?? "",
            lines: value.strings("lines"), content: value.text("content"),
            choices: value.objects("choices").map {
                MobileBotChoice(id: $0.text("id") ?? "", label: $0.text("label") ?? "", detail: $0.text("detail"),
                                unavailable: $0.text("unavailable"))
            },
            settled: value.text("settled"), blocked: value.text("blocked"), other: value.flag("other"), digest: nil)
    }

    static func request(_ value: JSON) -> MobileRequest {
        MobileRequest(id: value.text("id") ?? "", approval: value.flag("approval"), notes: value.strings("notes"),
                      questions: value.objects("questions").map { question in
                          MobileQuestion(id: question.text("id") ?? "", prompt: question.text("prompt") ?? "", multiple: question.flag("multiple"),
                                         options: question.objects("options").map { MobileOption(id: $0.text("id") ?? "", label: $0.text("label") ?? "") })
                      })
    }

    static func computerKind(_ value: String?) -> ComputerStatusKind {
        switch value {
        case "online": return .online
        case "connecting": return .connecting
        case "access_denied": return .accessDenied
        case "update_needed": return .updateNeeded
        default: return .offline
        }
    }

    static func failureKind(_ value: String) -> CallFailureKind {
        switch value {
        case "connecting": return .connecting
        case "busy": return .busy
        case "did_not_answer": return .didNotAnswer
        case "access_denied": return .accessDenied
        case "update_needed": return .updateNeeded
        case "may_have_happened": return .mayHaveHappened
        default: return .offline
        }
    }
}

private final class DemoCore: CoreObjects, @unchecked Sendable {
    unowned let world: DemoWorld
    init(world: DemoWorld) { self.world = world }

    override func lists(_ sessions: MobileSessions, computer: String) throws -> MobileLists { DemoList(world.threadList(computer)) }
    override func thread(_ sessions: MobileSessions, computer: String, thread: String) throws -> MobileThread {
        DemoThread(world: world, state: world.conversation(thread))
    }
    override func composer(_ sessions: MobileSessions, computer: String, thread: String) -> MobileComposer {
        let state = world.conversation(thread)
        return DemoComposer(policy: world.filePolicy(computer, bot: false), sending: world.sending(thread)) { text, key in
            state.update {
                $0.revision += 1
                $0.working = true
                $0.runId = "run-demo"
                $0.messages.append(MobileMessage(id: "u-\(key)", role: "user", step: nil, text: text, attachments: false,
                                                 shortened: false, media: [], hidden: false, sendKeys: [key], outcome: nil))
            }
            try? await Task.sleep(nanoseconds: 2_500_000_000)
            state.update {
                $0.revision += 1
                $0.working = false
                $0.runId = nil
                $0.messages.append(MobileMessage(id: "a-\(key)", role: "assistant", step: nil,
                                                 text: "This is demo mode, so nothing ran. In the real app the computer would answer here.",
                                                 attachments: false, shortened: false, media: [], hidden: false, sendKeys: [], outcome: nil))
            }
        }
    }
    override func botComposer(_ sessions: MobileSessions, computer: String, bot: String) -> MobileComposer {
        let state = world.chat(computer, bot: bot)
        return DemoComposer(policy: world.filePolicy(computer, bot: true)) { text, key in
            let name = state.current.bots.first?.name ?? "The bot"
            state.update {
                $0.revision += 1
                $0.activity = "\(name) is thinking…"
                $0.messages.append(MobileBotMessage(id: "u-\(key)", owner: true, text: text, placeholder: nil, media: [], sendKeys: [key], card: nil,
                                                    cards: [], applets: []))
            }
            try? await Task.sleep(nanoseconds: 2_500_000_000)
            state.update {
                $0.revision += 1
                $0.activity = nil
                $0.messages.append(MobileBotMessage(id: "b-\(key)", owner: false,
                                                    text: "Demo mode: I can't run anything, but this is where my answer would appear.",
                                                    placeholder: nil, media: [], sendKeys: [], card: nil, cards: [], applets: []))
            }
        }
    }
    override func media(_ sessions: MobileSessions, computer: String, thread: String) -> MobileThreadMedia { DemoMedia(world: world, thread: thread) }
    override func botMedia(_ sessions: MobileSessions, computer: String, bot: String) -> MobileBotMedia { DemoBotMedia(world: world) }
    override func botApplets(_ sessions: MobileSessions, computer: String, bot: String) -> MobileApplets { DemoApplets(world: world) }
    override func threadApplets(_ sessions: MobileSessions, computer: String, thread: String) -> MobileApplets { DemoApplets(world: world) }
    override func workspace(_ sessions: MobileSessions, computer: String, thread: String) -> MobileWorkspace { DemoWorkspace(world: world) }
    override func bots(_ sessions: MobileSessions, computer: String, bot: String?) throws -> MobileBots { DemoBots(world.chat(computer, bot: bot)) }
    override func threadStart(_ sessions: MobileSessions, computer: String) -> MobileThreadStart { DemoStart(world: world) }
    override func botPanel(_ sessions: MobileSessions, computer: String, bot: String) -> MobileBotPanel {
        world.panels.panel(bot: bot, chat: world.chat(computer, bot: bot))
    }
    override func botBrowser(_ sessions: MobileSessions, computer: String, bot: String, width: UInt32, fps: UInt32) throws -> MobileBotBrowser {
        world.panels.browser(bot: bot, fps: fps)
    }
    override func home(_ sessions: MobileSessions) throws -> MobileHome { world.home }
    override func reach(_ sessions: MobileSessions, computer: String) -> [MobileReach] { world.reach(computer) }
    override func links(_ sessions: MobileSessions) -> MobileThreadLinks { DemoLinks(peeks: world.linkPeeks) }
}

/// Linked threads the home doesn't list, answered from `linkPeeks` in the fixture after a short wait.
private final class DemoLinks: MobileThreadLinks, @unchecked Sendable {
    let peeks: JSON
    init(peeks: JSON) { self.peeks = peeks; super.init(noHandle: NoHandle()) }
    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }
    override func kept(computer: String?, thread: String) -> MobileThreadPeek? { nil }
    override func peek(computer: String?, thread: String) async -> MobileThreadPeek {
        try? await Task.sleep(nanoseconds: 400_000_000)
        let value = peeks.object(thread)
        let reach: MobileThreadReach
        switch value?.text("reach") {
        case "readable": reach = .readable
        case "unreachable": reach = .unreachable
        default: reach = .notHere
        }
        return MobileThreadPeek(thread: thread, computer: value?.text("computer") ?? computer, reach: reach, title: value?.text("title"),
                                activity: value?.text("activity"), archived: false, failure: reach == .unreachable ? .offline : nil)
    }
}

private final class DemoSessions: MobileSessions, @unchecked Sendable {
    unowned let world: DemoWorld
    init(world: DemoWorld) { self.world = world; super.init(noHandle: NoHandle()) }
    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }
    override func statuses() -> SessionStatuses { SessionStatuses(revision: 1, computers: world.computers) }
    override func nextStatuses(afterRevision: UInt64) async -> SessionStatuses { await demoForever() }
    override func networkChanged() {}
    override func peersChanged() throws {}
    override func setForeground(foreground: Bool) throws {}
    override func forget(computer: String) throws {}
    override func connections() -> [MobileConnectionInfo] { [] }
}

private final class DemoList: MobileLists, @unchecked Sendable {
    let value: MobileThreadList
    init(_ value: MobileThreadList) { self.value = value; super.init(noHandle: NoHandle()) }
    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }
    override func current() -> MobileThreadList { value }
    override func next(after: UInt64) async -> MobileThreadList { await demoForever() }
    override func stop() {}
}

private final class DemoThread: MobileThread, @unchecked Sendable {
    let state: DemoState<MobileConversation>
    let actions: DemoActions
    init(world: DemoWorld, state: DemoState<MobileConversation>) {
        self.state = state
        actions = DemoActions(world: world, state: state)
        super.init(noHandle: NoHandle())
    }
    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }
    override func current() -> MobileConversation { state.current }
    override func next(after: UInt64) async -> MobileConversation { await state.next(after: after) }
    override func controls() -> MobileThreadActions { actions }
    override func earlier() {}
    override func latest() {}
    override func stop() {}
}

private final class DemoActions: MobileThreadActions, @unchecked Sendable {
    unowned let world: DemoWorld
    let state: DemoState<MobileConversation>
    init(world: DemoWorld, state: DemoState<MobileConversation>) {
        self.world = world
        self.state = state
        super.init(noHandle: NoHandle())
    }
    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }
    override func answer(request: String, selections: [String: [String]]) async -> MobileActionFailure? {
        state.update { $0.revision += 1; $0.requests.removeAll { $0.id == request } }
        return nil
    }
    override func models(revision: String?) async -> MobileModels { world.models() }
    override func setAccess(mode: String, revision: UInt64) async -> MobileActionFailure? {
        state.update { $0.revision += 1; $0.settingsRevision = revision + 1; $0.access = mode }
        return nil
    }
    override func setModel(model: MobileModel, effort: String?, revision: UInt64?) async -> MobileActionFailure? {
        state.update {
            $0.revision += 1
            $0.settingsRevision = (revision ?? 1) + 1
            $0.model = MobileModelSelection(id: model.id, provider: model.provider, instance: model.instance, effort: effort)
        }
        return nil
    }
    override func steer(run: String, text: String) async -> MobileActionFailure? { nil }
    override func stopTurn(run: String) async -> MobileActionFailure? {
        state.update { $0.revision += 1; $0.working = false; $0.runId = nil }
        return nil
    }
    override func watchCatalog() throws -> MobileLists {
        DemoList(MobileThreadList(revision: 1, loaded: true, modelRevision: "m1", threads: [], failure: nil, reason: nil))
    }
    override func keptSuggestions() -> MobileSuggestions {
        MobileSuggestions(items: world.suggestions(), fresh: false, failure: nil)
    }
    override func suggestions() async -> MobileSuggestions {
        try? await Task.sleep(nanoseconds: 300_000_000)
        return MobileSuggestions(items: world.suggestions(), fresh: true, failure: nil)
    }
    override func searchFiles(query: String) async -> MobileFileMatches {
        try? await Task.sleep(nanoseconds: 200_000_000)
        return MobileFileMatches(query: query, items: world.searchFiles(query), failure: nil)
    }
}

private final class DemoComposer: MobileComposer, @unchecked Sendable {
    let deliver: (String, String) async -> Void
    let policy: MobileFilePolicy
    let outbox: DemoState<MobileOutbox>
    var sent = 0
    init(policy: MobileFilePolicy, sending: [MobileOutgoing] = [], deliver: @escaping (String, String) async -> Void) {
        self.policy = policy
        self.deliver = deliver
        outbox = DemoState(MobileOutbox(revision: 1, rows: sending)) { $0.revision }
        super.init(noHandle: NoHandle())
    }
    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }
    override func currentOutbox() -> MobileOutbox { outbox.current }
    override func nextOutbox(after: UInt64) async -> MobileOutbox { await outbox.next(after: after) }
    override func hasPending() -> Bool { false }
    override func discardPending() -> Bool { false }
    override func confirmOutgoing(confirmed: [String]) {
        guard outbox.current.rows.contains(where: { $0.keys.allSatisfy(confirmed.contains) }) else { return }
        outbox.update { $0.revision += 1; $0.rows.removeAll { $0.keys.allSatisfy(confirmed.contains) } }
    }
    override func retry() async -> MobileSendResult { MobileSendResult(failure: nil, reason: nil) }
    override func filePolicy() async -> MobileFilePolicy { policy }
    override func sendMessage(text: String, photos: [MobilePhoto], files: [MobileFile], skill: String?, replyTo: String?) async -> MobileSendResult {
        await post(skill.map { "[\($0)] \(text)" } ?? text, photos: photos.count, files: files.count)
    }
    override func send(text: String, photos: [MobilePhoto]) async -> MobileSendResult {
        await post(text, photos: photos.count, files: 0)
    }
    private func post(_ text: String, photos: Int, files: Int) async -> MobileSendResult {
        sent += 1
        let key = "demo-\(sent)"
        outbox.update {
            $0.revision += 1
            $0.rows.append(MobileOutgoing(id: key, text: text, photos: UInt32(photos), files: UInt32(files), pictures: [], status: .sending,
                                          keys: [key], beforeDispatch: nil))
        }
        try? await Task.sleep(nanoseconds: 400_000_000)
        outbox.update { box in
            box.revision += 1
            box.rows = box.rows.map { var row = $0; if row.id == key { row.status = .sent }; return row }
        }
        await deliver(text, key)
        return MobileSendResult(failure: nil, reason: nil)
    }
}

private final class DemoMedia: MobileThreadMedia, @unchecked Sendable {
    unowned let world: DemoWorld
    let thread: String
    init(world: DemoWorld, thread: String) { self.world = world; self.thread = thread; super.init(noHandle: NoHandle()) }
    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }
    override func fullText(message: String, previous: String?, next: String?) async -> String? {
        world.fullText(thread: thread, message: message)
    }
    override func image(message: String, item: MobileMedia) async -> MobileImage {
        await world.picture(item)
    }
}

private final class DemoBotMedia: MobileBotMedia, @unchecked Sendable {
    unowned let world: DemoWorld
    init(world: DemoWorld) { self.world = world; super.init(noHandle: NoHandle()) }
    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }
    override func image(item: MobileMedia) async -> MobileImage { await world.picture(item) }
    override func info(item: MobileMedia) async -> MobileFileInfo { world.botFile(item.path) }
    override func save(item: MobileMedia, to: String) async -> MobileFileInfo {
        let info = world.botFile(item.path)
        if info.reason == nil { try? Data("Demo file: \(item.name)".utf8).write(to: URL(fileURLWithPath: to)) }
        return info
    }
}

/// Applets from `applets` in demo.json, built into a page by the core's own page builder; saves stay here.
private final class DemoApplets: MobileApplets, @unchecked Sendable {
    unowned let world: DemoWorld
    private let lock = NSLock()
    private var saved: [String: String] = [:]
    init(world: DemoWorld) { self.world = world; super.init(noHandle: NoHandle()) }
    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }
    override func `open`(message: String, applet: MobileAppletRef, appearance: MobileAppletAppearance) async -> MobileAppletPage {
        try? await Task.sleep(nanoseconds: 300_000_000)
        guard let source = world.appletSource(applet.appletId) else {
            return MobileAppletPage(html: nil, reason: "Can’t be read", fromCopy: false)
        }
        lock.lock()
        let state = saved[applet.appletId]
        lock.unlock()
        let html = mobileAppletDocument(sourceJson: source, stateJson: state, appearance: appearance)
        return MobileAppletPage(html: html, reason: html == nil ? "Can’t be read" : nil, fromCopy: false)
    }
    override func saveState(message: String, applet: MobileAppletRef, stateJson: String) async -> String? {
        lock.lock()
        saved[applet.appletId] = stateJson
        lock.unlock()
        return nil
    }
}

private final class DemoWorkspace: MobileWorkspace, @unchecked Sendable {
    unowned let world: DemoWorld
    init(world: DemoWorld) { self.world = world; super.init(noHandle: NoHandle()) }
    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }
    override func files(path: String) async throws -> [WorkspaceEntry] {
        try? await Task.sleep(nanoseconds: 150_000_000)
        guard let entries = world.files(path) else { throw WorkspaceError.Call(kind: .didNotAnswer, detail: "The computer didn’t answer.") }
        return entries
    }
    override func preview(path: String) async throws -> WorkspacePreview {
        if let text = world.preview(path) { return .text(content: text) }
        if let bytes = world.image(path) { return .image(bytes: bytes) }
        throw WorkspaceError.Call(kind: .didNotAnswer, detail: "This file can’t be shown.")
    }
}

private final class DemoBots: MobileBots, @unchecked Sendable {
    let state: DemoState<MobileBotView>
    init(_ state: DemoState<MobileBotView>) { self.state = state; super.init(noHandle: NoHandle()) }
    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }
    override func current() -> MobileBotView { state.current }
    override func next(after: UInt64) async -> MobileBotView { await state.next(after: after) }
    override func face(bot: String) async -> Data? { nil }
    override func answer(card: String, choice: String) async -> MobileActionFailure? {
        try? await Task.sleep(nanoseconds: 300_000_000)
        state.update { view in
            view.revision += 1
            view.messages = view.messages.map { message in
                guard var shown = message.card, shown.id == card else { return message }
                let label = shown.choices.first { $0.id == choice }?.label
                shown.choices = []
                shown.other = false
                shown.settled = label.map { "Answered: \($0)" } ?? "Answered"
                var message = message
                message.card = shown
                return message
            }
        }
        return nil
    }
    /// A reaction is set at once, as the computer answers it.
    override func react(message: String, emoji: String?) async -> MobileActionFailure? {
        state.update { view in
            view.revision += 1
            view.messages = view.messages.map { row in
                guard row.id == message, !row.owner else { return row }
                var row = row
                row.reaction = emoji
                row.reactionPending = false
                return row
            }
        }
        return nil
    }
    override func stop() {}
}

private final class DemoStart: MobileThreadStart, @unchecked Sendable {
    unowned let world: DemoWorld
    init(world: DemoWorld) { self.world = world; super.init(noHandle: NoHandle()) }
    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }
    override func projects() async -> MobileProjectChoices { world.projects() }
    override func create(project: String?) async -> MobileThreadStartResult {
        try? await Task.sleep(nanoseconds: 300_000_000)
        return MobileThreadStartResult(thread: MobileThreadRow(id: "t-empty", title: "New thread", project: project, activity: nil, updatedAt: nil), failure: nil)
    }
}

/// Pairing that walks through fixed steps: the route picks where it starts.
final class DemoPairing: MobilePairing, @unchecked Sendable {
    let first: PairingStep
    init(first: PairingStep) { self.first = first; super.init(noHandle: NoHandle()) }
    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }
    override func directAvailable() -> Bool { true }
    override func inspectInvitation(input: String, arrival: InvitationArrival) throws -> InvitationDetails {
        InvitationDetails(needsCode: true, discoveryInstances: [], discoveryServiceType: "", tcpCandidates: [],
                          hasTailnetRoute: false, hasAlternativeRoute: false)
    }
    override func startDirect(address: String, code: String, deviceName: String) throws -> PairingAttempt { DemoAttempt(first) }
    override func startInvitation(input: String, arrival: InvitationArrival, deviceName: String) throws -> PairingAttempt { DemoAttempt(first) }

    static func step(_ name: String) -> PairingStep? {
        switch name {
        case "code": return .needsCode(attemptsLeft: 3, retry: false)
        case "wrong-code": return .needsCode(attemptsLeft: 2, retry: true)
        case "connecting", "invite": return .connecting
        case "waiting": return .waitingForAllow(shortId: "7Q2KX9MD")
        case "paired": return .paired(identity: "studio", name: "Studio Mac", sessionError: nil)
        case "failed": return .failed(error: .Unreachable, attemptsLeft: nil)
        default: return nil
        }
    }
}

private final class DemoAttempt: PairingAttempt, @unchecked Sendable {
    let state: DemoState<PairingStatus>
    init(_ first: PairingStep) {
        state = DemoState(PairingStatus(revision: 1, step: first)) { $0.revision }
        super.init(noHandle: NoHandle())
    }
    required init(unsafeFromHandle handle: UInt64) { fatalError("demo only") }
    private func go(_ step: PairingStep) { state.update { $0 = PairingStatus(revision: $0.revision + 1, step: step) } }
    override func status() -> PairingStatus { state.current }
    override func nextStatus(afterRevision: UInt64) async -> PairingStatus { await state.next(after: afterRevision) }
    override func cancel() { go(.cancelled) }
    override func submitCode(code: String) throws {
        go(code == "000000" ? .needsCode(attemptsLeft: 2, retry: true) : .waitingForAllow(shortId: "7Q2KX9MD"))
    }
    override func updateDiscovery(instance: String, addresses: [String]) {}
}
