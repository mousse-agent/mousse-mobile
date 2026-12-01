import SwiftUI

/// Opens the core objects that views read. Views open them through `\.coreObjects` instead of
/// calling the constructors, so the debug demo mode can serve fixture data (docs/agent-ui-loop.md).
class CoreObjects: @unchecked Sendable {
    func lists(_ sessions: MobileSessions, computer: String) throws -> MobileLists {
        try MobileLists(sessions: sessions, computer: computer)
    }
    func thread(_ sessions: MobileSessions, computer: String, thread: String) throws -> MobileThread {
        try MobileThread(sessions: sessions, computer: computer, thread: thread)
    }
    func composer(_ sessions: MobileSessions, computer: String, thread: String) -> MobileComposer {
        MobileComposer(sessions: sessions, computer: computer, thread: thread)
    }
    func botComposer(_ sessions: MobileSessions, computer: String, bot: String) -> MobileComposer {
        MobileComposer.forBot(sessions: sessions, computer: computer, bot: bot)
    }
    func media(_ sessions: MobileSessions, computer: String, thread: String) -> MobileThreadMedia {
        MobileThreadMedia(sessions: sessions, computer: computer, thread: thread)
    }
    func workspace(_ sessions: MobileSessions, computer: String, thread: String) -> MobileWorkspace {
        MobileWorkspace(sessions: sessions, computer: computer, thread: thread)
    }
    func bots(_ sessions: MobileSessions, computer: String, bot: String?) throws -> MobileBots {
        try MobileBots(sessions: sessions, computer: computer, bot: bot)
    }
    func botMedia(_ sessions: MobileSessions, computer: String, bot: String) -> MobileBotMedia {
        MobileBotMedia(sessions: sessions, computer: computer, bot: bot)
    }
    func botApplets(_ sessions: MobileSessions, computer: String, bot: String) -> MobileApplets {
        MobileApplets.forBot(sessions: sessions, computer: computer, bot: bot)
    }
    func threadApplets(_ sessions: MobileSessions, computer: String, thread: String) -> MobileApplets {
        MobileApplets.forThread(sessions: sessions, computer: computer, thread: thread)
    }
    func threadStart(_ sessions: MobileSessions, computer: String) -> MobileThreadStart {
        MobileThreadStart(sessions: sessions, computer: computer)
    }
    func botPanel(_ sessions: MobileSessions, computer: String, bot: String) -> MobileBotPanel {
        MobileBotPanel(sessions: sessions, computer: computer, bot: bot)
    }
    func botBrowser(_ sessions: MobileSessions, computer: String, bot: String, width: UInt32, fps: UInt32) throws -> MobileBotBrowser {
        try MobileBotBrowser(sessions: sessions, computer: computer, bot: bot, width: width, fps: fps)
    }
    func home(_ sessions: MobileSessions) throws -> MobileHome {
        try MobileHome(sessions: sessions)
    }
    func reach(_ sessions: MobileSessions, computer: String) -> [MobileReach] {
        sessions.reach(computer: computer)
    }
    func links(_ sessions: MobileSessions) -> MobileThreadLinks {
        MobileThreadLinks(sessions: sessions)
    }
}

private struct CoreObjectsKey: EnvironmentKey {
    static let defaultValue = CoreObjects()
}

extension EnvironmentValues {
    var coreObjects: CoreObjects {
        get { self[CoreObjectsKey.self] }
        set { self[CoreObjectsKey.self] = newValue }
    }
}
