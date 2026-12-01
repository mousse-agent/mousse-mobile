package work.mousse.mobile

import androidx.compose.runtime.staticCompositionLocalOf
import uniffi.mousse_mobile_core.MobileApplets
import uniffi.mousse_mobile_core.MobileBotBrowser
import uniffi.mousse_mobile_core.MobileBotPanel
import uniffi.mousse_mobile_core.MobileBotMedia
import uniffi.mousse_mobile_core.MobileBots
import uniffi.mousse_mobile_core.MobileComposer
import uniffi.mousse_mobile_core.MobileHome
import uniffi.mousse_mobile_core.MobileLists
import uniffi.mousse_mobile_core.MobileReach
import uniffi.mousse_mobile_core.MobileSessions
import uniffi.mousse_mobile_core.MobileThread
import uniffi.mousse_mobile_core.MobileThreadLinks
import uniffi.mousse_mobile_core.MobileThreadMedia
import uniffi.mousse_mobile_core.MobileThreadStart
import uniffi.mousse_mobile_core.MobileWorkspace

/**
 * Opens the core objects that screens read. Screens open them through [LocalCoreObjects] instead of
 * calling the constructors, so the debug demo mode can serve fixture data (docs/agent-ui-loop.md).
 */
internal open class CoreObjects {
    open fun lists(sessions: MobileSessions, computer: String) = MobileLists(sessions, computer)
    open fun thread(sessions: MobileSessions, computer: String, thread: String) = MobileThread(sessions, computer, thread)
    open fun composer(sessions: MobileSessions, computer: String, thread: String) = MobileComposer(sessions, computer, thread)
    open fun botComposer(sessions: MobileSessions, computer: String, bot: String) = MobileComposer.forBot(sessions, computer, bot)
    open fun media(sessions: MobileSessions, computer: String, thread: String) = MobileThreadMedia(sessions, computer, thread)
    open fun workspace(sessions: MobileSessions, computer: String, thread: String) = MobileWorkspace(sessions, computer, thread)
    open fun bots(sessions: MobileSessions, computer: String, bot: String?) = MobileBots(sessions, computer, bot)
    open fun botMedia(sessions: MobileSessions, computer: String, bot: String) = MobileBotMedia(sessions, computer, bot)
    open fun botApplets(sessions: MobileSessions, computer: String, bot: String) = MobileApplets.forBot(sessions, computer, bot)
    open fun threadApplets(sessions: MobileSessions, computer: String, thread: String) = MobileApplets.forThread(sessions, computer, thread)
    open fun threadStart(sessions: MobileSessions, computer: String) = MobileThreadStart(sessions, computer)
    open fun botPanel(sessions: MobileSessions, computer: String, bot: String) = MobileBotPanel(sessions, computer, bot)
    open fun botBrowser(sessions: MobileSessions, computer: String, bot: String, width: UInt, fps: UInt) =
        MobileBotBrowser(sessions, computer, bot, width, fps)
    open fun home(sessions: MobileSessions) = MobileHome(sessions)
    open fun reach(sessions: MobileSessions, computer: String): List<MobileReach> = sessions.reach(computer)
    open fun links(sessions: MobileSessions) = MobileThreadLinks(sessions)
}

internal val LocalCoreObjects = staticCompositionLocalOf { CoreObjects() }
