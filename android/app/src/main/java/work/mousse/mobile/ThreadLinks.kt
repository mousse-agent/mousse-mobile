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
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.snapshots.SnapshotStateList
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
import uniffi.mousse_mobile_core.parseMousseLink

/** A thread to open over the current screen: on which computer, its id there, and a title to show while it loads. */
internal data class ThreadToOpen(val computer: String, val thread: String, val title: String)

private val threadStackSaver = listSaver<SnapshotStateList<ThreadToOpen>, String>(
    save = { stack -> stack.flatMap { listOf(it.computer, it.thread, it.title) } },
    restore = { saved -> mutableStateListOf(*saved.chunked(3).map { ThreadToOpen(it[0], it[1], it[2]) }.toTypedArray()) },
)

/** Opens a thread over the current screen; Back comes back. Absent outside a [ThreadLinkHost]. */
internal val LocalOpenThread = staticCompositionLocalOf<((ThreadToOpen) -> Unit)?> { null }

/** A thread opened by a [ThreadLinkHost] covers the screen now: what only shows over the screen (a small window) waits. */
internal val LocalThreadOver = staticCompositionLocalOf { false }

/** Opens a thread a link names, on its computer, with the best title known. Absent outside a [ThreadLinkHost]. */
internal val LocalOpenLink = staticCompositionLocalOf<((MobileThreadLink) -> Unit)?> { null }

/**
 * The screen of one computer's text (a thread, a bot chat): a `mousse://` link tapped in it opens in the app through the
 * home's [LinkOpener] (MessageLinks.kt), with this computer as where a plain thread id lives; a link handed to
 * [LocalUriHandler] (a table cell, any text without chips) does the same, and never reaches the browser. A row of the bot
 * panel opens its thread over this screen; Back goes back one at a time.
 */
@Composable
internal fun ThreadLinkHost(
    sessions: MobileSessions,
    computer: String,
    titleOf: (MobileThreadLink) -> String? = { null },
    content: @Composable () -> Unit,
) {
    // Saved with the screen: a link tapped in a thread opened here puts a screen over this one, and Back must find the
    // thread still open when this screen comes back.
    val stack = rememberSaveable(computer, saver = threadStackSaver) { mutableStateListOf<ThreadToOpen>() }
    val system = LocalUriHandler.current
    val opener = LocalLinkOpener.current
    val open: (ThreadToOpen) -> Unit = { stack.add(it); opener?.moved() }
    val close: () -> Unit = { stack.removeAt(stack.lastIndex); opener?.moved() }
    val currentTitle by rememberUpdatedState(titleOf)
    val openLink: (MobileThreadLink) -> Unit = remember(computer, opener) {
        { link ->
            val address = parseMousseLink("mousse://thread/" + link.id)
            when {
                opener != null && address != null -> opener.open(address.copy(label = link.label ?: currentTitle(link)), computer)
                link.node == null -> open(ThreadToOpen(computer, link.thread, link.label ?: currentTitle(link) ?: "Thread"))
            }
        }
    }
    val links = remember(system, opener, computer) {
        object : UriHandler {
            override fun openUri(uri: String) {
                val link = parseMousseLink(uri)
                when {
                    link != null && opener != null -> opener.open(link, computer)
                    link?.thread != null -> openLink(link.thread!!)
                    // Any other Mousse address stays in the app, even one it can't read.
                    uri.trim().startsWith(MOUSSE_SCHEME, ignoreCase = true) -> Unit
                    else -> system.openUri(uri)
                }
            }
        }
    }
    CompositionLocalProvider(
        LocalUriHandler provides links, LocalOpenThread provides open, LocalOpenLink provides openLink,
        LocalThreadOver provides stack.isNotEmpty(), LocalLinkSource provides computer,
    ) {
        Box(Modifier.fillMaxSize()) {
            content()
            stack.lastOrNull()?.let { top ->
                BackHandler { close() }
                // Takes every touch, also while the thread is still loading, so none reaches the screen under it.
                Box(Modifier.fillMaxSize().background(Mousse.colors.canvas).pointerInput(Unit) { detectTapGestures { } }) {
                    val owner = remember(top.computer) { sessions.statuses().computers.find { it.identity == top.computer } }
                    ThreadScreen(sessions, top.computer, top.thread, top.title, owner, back = close)
                }
            }
        }
    }
}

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
    val opener = LocalLinkOpener.current
    val from = LocalLinkSource.current
    Column(modifier.fillMaxWidth()) {
        links.forEach { link ->
            // The bot's own word for a thread it started, else what the phone learns of it by id.
            val address = remember(link.id) { parseMousseLink("mousse://thread/" + link.id) }
            val look = address?.let { opener?.look(it, from) }
            val known = describe(link) ?: look?.let { LinkedThread(it.label, it.status, it.tone) }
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
