package work.mousse.mobile

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.UriHandler
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import uniffi.mousse_mobile_core.MobileSessions
import uniffi.mousse_mobile_core.MobileThreadLink
import uniffi.mousse_mobile_core.parseThreadLink

/** A thread to open over the current screen: on which computer, its id there, and a title to show while it loads. */
internal data class ThreadToOpen(val computer: String, val thread: String, val title: String)

/** Opens a thread over the current screen; Back comes back. Absent outside a [ThreadLinkHost]. */
internal val LocalOpenThread = staticCompositionLocalOf<((ThreadToOpen) -> Unit)?> { null }

/** A thread opened by a [ThreadLinkHost] covers the screen now: what only shows over the screen (a small window) waits. */
internal val LocalThreadOver = staticCompositionLocalOf { false }

/** Opens a thread a link names, on its computer, with the best title known. Absent outside a [ThreadLinkHost]. */
internal val LocalOpenLink = staticCompositionLocalOf<((MobileThreadLink) -> Unit)?> { null }

/**
 * Opens threads over [content]: a `mousse://thread/…` link tapped in any message (through [LocalUriHandler], so the
 * Markdown renderer needs no change), a row of the bot panel, or a link row. Each opened thread can open more; Back
 * goes back one at a time. A link to a thread on another of the person's computers says it can't open here yet.
 */
@Composable
internal fun ThreadLinkHost(
    sessions: MobileSessions,
    computer: String,
    titleOf: (MobileThreadLink) -> String? = { null },
    content: @Composable () -> Unit,
) {
    val stack = remember(computer) { mutableStateListOf<ThreadToOpen>() }
    var elsewhere by remember { mutableStateOf(false) }
    val system = LocalUriHandler.current
    val open: (ThreadToOpen) -> Unit = { stack.add(it) }
    val currentTitle by rememberUpdatedState(titleOf)
    val openLink: (MobileThreadLink) -> Unit = remember(computer) {
        { link ->
            val owner = threadComputer(computer, link)
            if (owner == null) elsewhere = true
            else stack.add(ThreadToOpen(owner, link.thread, link.label ?: currentTitle(link) ?: "Thread"))
        }
    }
    val links = remember(system, openLink) {
        object : UriHandler {
            override fun openUri(uri: String) {
                parseThreadLink(uri)?.let(openLink) ?: system.openUri(uri)
            }
        }
    }
    CompositionLocalProvider(
        LocalUriHandler provides links, LocalOpenThread provides open, LocalOpenLink provides openLink,
        LocalThreadOver provides stack.isNotEmpty(),
    ) {
        Box(Modifier.fillMaxSize()) {
            content()
            stack.lastOrNull()?.let { top ->
                BackHandler { stack.removeAt(stack.lastIndex) }
                // Takes every touch, also while the thread is still loading, so none reaches the screen under it.
                Box(Modifier.fillMaxSize().background(Mousse.colors.canvas).pointerInput(Unit) { detectTapGestures { } }) {
                    val owner = remember(top.computer) { sessions.statuses().computers.find { it.identity == top.computer } }
                    ThreadScreen(sessions, top.computer, top.thread, top.title, owner, back = { stack.removeAt(stack.lastIndex) })
                }
            }
        }
    }
    if (elsewhere) {
        MousseSheet("A thread on another computer", onDismiss = { elsewhere = false }) {
            SheetNote("It runs on another of your computers, which the phone can’t open yet. Open it in Mousse on your computer.")
        }
    }
}

/**
 * The computer a link's thread is on: the one the message came from. A `<node>:<id>` link names a thread of another of
 * the person's computers by its desktop node id, which no paired computer tells a phone yet (docs/phone-bot-panel.md,
 * gap 6), so it can't be opened here.
 */
internal fun threadComputer(current: String, link: MobileThreadLink): String? = if (link.node == null) current else null

/** What the phone knows of a linked thread: its title, and how it stands when the bot started it. */
internal data class LinkedThread(val title: String, val status: String? = null, val tone: Tone = Tone.Neutral)

/**
 * The threads a message links to, each a full-width row under it (at least 48dp), since a link inside text is too
 * small to tap: its title (the link's own words, else the bot's name for it) and, when known, how it stands.
 */
@Composable
internal fun ThreadLinkRows(links: List<MobileThreadLink>, describe: (MobileThreadLink) -> LinkedThread?, modifier: Modifier = Modifier) {
    val open = LocalOpenLink.current
    if (links.isEmpty() || open == null) return
    val c = Mousse.colors
    Column(modifier.fillMaxWidth()) {
        links.forEach { link ->
            val known = describe(link)
            Row(
                Modifier.fillMaxWidth().padding(vertical = 2.dp).heightIn(min = MousseTokens.touch)
                    .clip(MousseShapes.control).background(c.sunken)
                    .clickable(role = Role.Button, onClickLabel = "Open thread") { open(link) }
                    .padding(start = 12.dp, end = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(MousseIcons.chat, c.accentText, size = 18.dp)
                Spacer(Modifier.width(10.dp))
                Text(link.label ?: known?.title ?: "Thread", style = Mousse.type.subhead, color = c.text, maxLines = 1,
                    overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                known?.status?.let { status ->
                    Spacer(Modifier.width(8.dp))
                    StatusChip(status, known.tone)
                }
                Chevron()
            }
        }
    }
}
