package work.mousse.mobile

import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.CustomAccessibilityAction
import kotlinx.coroutines.CoroutineScope
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.ComputerStatus
import uniffi.mousse_mobile_core.ComputerStatusKind
import uniffi.mousse_mobile_core.MobileHome
import uniffi.mousse_mobile_core.MobileHomeBot
import uniffi.mousse_mobile_core.MobileHomeComputer
import uniffi.mousse_mobile_core.MobileHomeThread
import uniffi.mousse_mobile_core.MobileHomeView
import uniffi.mousse_mobile_core.MobileSessions

/** Where the home opens. The app opens on Threads; demo mode can start anywhere (docs/agent-ui-loop.md). */
internal data class HomeStart(
    val tab: String = TAB_THREADS,
    val filter: String = FILTER_ALL,
    val stack: List<String> = emptyList(),
    val newThread: Boolean = false,
    val newProject: String? = null,
    val selecting: Int = 0,
)

internal const val TAB_THREADS = "threads"
internal const val TAB_BOTS = "bots"
internal const val TAB_USAGE = "usage"
internal const val FILTER_ALL = "all"
private const val FILTER_UNREAD = "unread"
private const val FILTER_NEEDS = "needs"
private const val FILTER_WORKING = "working"

/** One screen above the home, written as a route so it survives a configuration change. */
internal sealed interface Above {
    val route: String
    data class Thread(val computer: String, val id: String, val title: String) : Above {
        override val route get() = listOf("thread", computer, id, title).joinToString("\u001f")
    }
    data class Bot(val computer: String, val id: String, val name: String) : Above {
        override val route get() = listOf("bot", computer, id, name).joinToString("\u001f")
    }
    data object Settings : Above { override val route get() = "settings" }
    data class Computer(val id: String) : Above { override val route get() = "computer\u001f$id" }
    data object Archived : Above { override val route get() = "archived" }

    companion object {
        fun parse(route: String): Above? {
            val parts = route.split('\u001f')
            return when (parts.firstOrNull()) {
                "thread" -> parts.takeIf { it.size == 4 }?.let { Thread(it[1], it[2], it[3]) }
                "bot" -> parts.takeIf { it.size == 4 }?.let { Bot(it[1], it[2], it[3]) }
                "settings" -> Settings
                "computer" -> parts.getOrNull(1)?.let(::Computer)
                "archived" -> Archived
                else -> null
            }
        }
    }
}

internal fun MobileHomeComputer.status() = ComputerStatus(id, name, kind)

/**
 * The one home: every paired computer's threads and bots together, newest first, with a computer only as a quiet label.
 * Threads, Bots and Usage are tabs; Settings (connections first) is at the top right.
 */
@Composable
internal fun HomeScreen(
    sessions: MobileSessions,
    home: MobileHome,
    writes: CoroutineScope,
    pair: () -> Unit,
    start: HomeStart = HomeStart(),
    pairLink: (String) -> Unit = { pair() },
) {
    var view by remember(home) { mutableStateOf(home.current()) }
    LaunchedEffect(home) { while (true) view = home.next(view.revision) }
    // How long a cold start takes to show the home, then its threads (SpeedLog.kt).
    LaunchedEffect(Unit) { Speed.coldStartMark("home shown") }
    val threadsShown = view.threads.isNotEmpty() || !view.loading
    LaunchedEffect(threadsShown) { if (threadsShown) Speed.coldStartMark("threads shown", last = true) }
    var tab by rememberSaveable { mutableStateOf(start.tab) }
    val stack = rememberSaveable(saver = androidx.compose.runtime.saveable.listSaver(
        save = { it.toList() }, restore = { it.toMutableStateList() },
    )) { start.stack.toMutableStateList() }
    var creating by rememberSaveable { mutableStateOf(start.newThread) }
    var creatingIn by rememberSaveable { mutableStateOf(start.newProject) }
    // Links in any text, and links from outside the app, open over the screen they came from (MessageLinks.kt).
    val core = LocalCoreObjects.current
    val linkScope = rememberCoroutineScope()
    val currentView by rememberUpdatedState(view)
    val opener = remember(sessions, home) {
        LinkOpener(core.links(sessions), linkScope, { currentView }, { stack.add(it.route) }, { pairLink(it) })
    }
    // Each screen keeps its own saved state (filter, search, scroll) while screens open over it; a closed one's goes.
    // It is kept by the screen's place in the stack, as one thread can be open twice (a link back to it).
    val screens = rememberSaveableStateHolder()
    val topKey = stack.lastOrNull()?.let { "${stack.lastIndex}/$it" }
    val pop: () -> Unit = {
        if (stack.isNotEmpty()) {
            screens.removeState("${stack.lastIndex}/${stack.removeAt(stack.lastIndex)}")
            opener.moved()
        }
    }
    BackHandler(topKey != null) { pop() }
    val open: (Above) -> Unit = { stack.add(it.route); opener.moved() }
    val openThread: (MobileHomeThread) -> Unit = { row ->
        open(Above.Thread(row.computer, row.id, row.title))
        // Desktop clears its unread "Done" when the thread is shown.
        if (row.unread) writes.launch { home.markSeen(row.computer, row.id) }
    }

    if (creating) {
        NewThreadFlow(view, home, creatingIn, dismiss = { creating = false }) { computer, thread ->
            creating = false
            open(Above.Thread(computer, thread.id, thread.title))
        }
    }

    val reduceMotion = Mousse.reduceMotion
    AnimatedContent(
        targetState = topKey,
        transitionSpec = {
            if (reduceMotion) fadeIn(tween(0)) togetherWith fadeOut(tween(0))
            else {
                val forward = stack.size > 0 && targetState != null
                (fadeIn(tween(180)) + slideInHorizontally(tween(220)) { if (forward) it / 8 else -it / 8 }) togetherWith fadeOut(tween(120))
            }
        },
        label = "Home",
    ) { key ->
        val shown = key?.substringAfter('/')?.let(Above::parse)
        // A screen closes only itself: one still sliding out (Forget's computer, gone from the view) leaves the rest.
        val back: () -> Unit = { if (key != null && topKey == key) pop() }
        screens.SaveableStateProvider(key ?: "home") {
            CompositionLocalProvider(LocalHomeWrites provides writes, LocalLinkOpener provides opener) {
                when (shown) {
                    null -> HomeTabs(view, home, tab, { tab = it }, start, open, openThread,
                        newThread = { creatingIn = null; creating = true })
                    // A thread link in it opens that thread over it; Back comes back (ThreadLinks.kt). A new thread from
                    // it starts in the same project, asking where only when more than one computer has it.
                    is Above.Thread -> ThreadLinkHost(sessions, shown.computer) {
                        ThreadScreen(sessions, shown.computer, shown.id, shown.title,
                            view.computers.firstOrNull { it.id == shown.computer }?.status(), back, newThread = {
                                creatingIn = (view.threads + view.archived)
                                    .firstOrNull { it.computer == shown.computer && it.id == shown.id }?.projectKey
                                creating = true
                            })
                    }
                    is Above.Bot -> BotsScreen(sessions, shown.computer,
                        view.computers.firstOrNull { it.id == shown.computer }?.name.orEmpty(), shown.id, shown.name, back) {}
                    Above.Settings -> SettingsScreen(sessions, view, back, pair) { open(Above.Computer(it)) }
                    is Above.Computer -> ComputerScreen(sessions, view, shown.id, back)
                    Above.Archived -> ArchivedScreen(view, home, back, openThread)
                }
            }
        }
    }
    LinkSheets(opener)
}

/** Where the home's writes run: the home's own scope, so leaving a screen never cancels a write on its way. */
private val LocalHomeWrites = staticCompositionLocalOf<CoroutineScope> { error("No home scope") }

private fun <T> List<T>.toMutableStateList() = mutableStateListOf<T>().also { it.addAll(this) }

@Composable
private fun HomeTabs(
    view: MobileHomeView,
    home: MobileHome,
    tab: String,
    setTab: (String) -> Unit,
    start: HomeStart,
    open: (Above) -> Unit,
    openThread: (MobileHomeThread) -> Unit,
    newThread: () -> Unit,
) {
    var query by rememberSaveable { mutableStateOf("") }
    var filter by rememberSaveable { mutableStateOf(start.filter) }
    val selected = remember {
        mutableStateListOf<String>().also { list -> list.addAll(view.threads.take(start.selecting).map { it.key }) }
    }
    BackHandler(selected.isNotEmpty()) { selected.clear() }
    val unreadThreads = view.threads.count { it.available && (it.unread || it.activity == "Input") }
    val unreadBots = view.bots.sumOf { it.bot.unread.toInt() }
    Box(Modifier.fillMaxSize().background(Mousse.colors.canvas)) {
        Column(Modifier.fillMaxSize()) {
            if (selected.isNotEmpty() && tab == TAB_THREADS) {
                SelectionActions(view, home, selected)
            } else {
                HomeTitleBar("Mousse") {
                    IconButton(MousseIcons.settings, "Settings", { open(Above.Settings) }, tint = Mousse.colors.text)
                }
            }
            Box(Modifier.weight(1f)) {
                when (tab) {
                    TAB_BOTS -> BotsTab(view, home, query, { query = it }) { open(Above.Bot(it.computer, it.bot.id, it.bot.name)) }
                    TAB_USAGE -> UsageTab(view, home)
                    else -> ThreadsTab(view, home, query, { query = it }, filter, { filter = it }, selected, open, openThread, newThread)
                }
            }
            BottomTabs(
                listOf(
                    HomeTab(TAB_THREADS, "Threads", MousseIcons.chat, unreadThreads),
                    HomeTab(TAB_BOTS, "Bots", MousseIcons.mouse, unreadBots),
                    HomeTab(TAB_USAGE, "Usage", MousseIcons.gauge),
                ),
                tab,
                { selected.clear(); setTab(it) },
            )
        }
    }
}

/** The quiet lines above a list for computers that can't be reached now; [bots] for the Bots tab's list. */
private fun LazyListScope.unreachable(view: MobileHomeView, bots: Boolean = false) {
    val quiet = view.computers.filter { it.kind != ComputerStatusKind.ONLINE && it.kind != ComputerStatusKind.CONNECTING }
    items(quiet, key = { "quiet-${it.id}" }) { computer ->
        val words = when (computer.kind) {
            ComputerStatusKind.OFFLINE -> when {
                bots && view.bots.any { it.computer == computer.id } -> "${computer.name} is offline · showing saved bots"
                !bots && computer.threads > 0u -> "${computer.name} is offline · showing saved threads"
                else -> "${computer.name} is offline"
            }
            ComputerStatusKind.UPDATE_NEEDED -> "${computer.name} needs an update"
            ComputerStatusKind.ACCESS_DENIED -> "${computer.name} no longer accepts this phone"
            else -> computer.name
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4 + 4.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(if (computer.kind == ComputerStatusKind.OFFLINE) MousseIcons.offline else MousseIcons.info, Mousse.colors.textMuted, size = 15.dp)
            Spacer(Modifier.width(8.dp))
            Text(words, style = Mousse.type.footnote, color = Mousse.colors.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ThreadsTab(
    view: MobileHomeView,
    home: MobileHome,
    query: String,
    setQuery: (String) -> Unit,
    filter: String,
    setFilter: (String) -> Unit,
    selected: MutableList<String>,
    open: (Above) -> Unit,
    openThread: (MobileHomeThread) -> Unit,
    newThread: () -> Unit,
) {
    val now = rememberNow()
    val several = view.computers.count { it.kind != ComputerStatusKind.ACCESS_DENIED } > 1
    val needle = query.trim().lowercase()
    val chips = buildList {
        add(FilterChip(FILTER_ALL, "All"))
        add(FilterChip(FILTER_UNREAD, "Unread", view.threads.count { it.unread }))
        add(FilterChip(FILTER_NEEDS, "Needs you", view.threads.count { it.activity == "Input" }))
        add(FilterChip(FILTER_WORKING, "Working", view.threads.count { it.activity == "Working" }))
        view.projects.filter { it.threads > 0u }.take(12).forEach { add(FilterChip("p:${it.key}", it.name)) }
    }
    val shown = view.threads.filter { row ->
        val passes = when {
            filter == FILTER_UNREAD -> row.unread
            filter == FILTER_NEEDS -> row.activity == "Input"
            filter == FILTER_WORKING -> row.activity == "Working"
            filter.startsWith("p:") -> row.projectKey == filter.removePrefix("p:")
            else -> true
        }
        passes && (needle.isEmpty() || row.title.lowercase().contains(needle) ||
            row.project.orEmpty().lowercase().contains(needle) || row.computerName.lowercase().contains(needle))
    }
    val bots = if (needle.isEmpty()) emptyList() else view.bots.filter { it.bot.name.lowercase().contains(needle) }
    val project = filter.takeIf { it.startsWith("p:") }?.removePrefix("p:")?.let { key -> view.projects.firstOrNull { it.key == key } }
    var refreshing by remember { mutableStateOf(false) }
    if (refreshing) LaunchedEffect(Unit) { delay(1500); refreshing = false }
    var asking by remember { mutableStateOf<MobileHomeThread?>(null) }
    var note by remember { mutableStateOf<String?>(null) }
    val keyboard = LocalSoftwareKeyboardController.current
    val scope = LocalHomeWrites.current
    val archive: (MobileHomeThread, Boolean) -> Unit = { row, force ->
        scope.launch { home.setArchived(row.computer, row.id, true, force)?.let { note = it.reason } }
    }
    Box(Modifier.fillMaxSize()) {
        PullToRefreshBox(refreshing, onRefresh = { refreshing = true; home.refresh() }, Modifier.fillMaxSize()) {
            LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 96.dp)) {
                item(key = "search") {
                    SearchField(query, setQuery, "Search threads and bots",
                        Modifier.padding(horizontal = MousseTokens.space4, vertical = MousseTokens.space2))
                }
                item(key = "chips") { FilterChipRow(chips, filter, setFilter, Modifier.padding(bottom = MousseTokens.space2)) }
                if (project != null && project.places.size > 1) item(key = "project-places") {
                    Text("On ${project.places.joinToString(" and ") { it.computerName }}", style = Mousse.type.footnote,
                        color = Mousse.colors.textSecondary, modifier = Modifier.padding(horizontal = MousseTokens.space4 + 4.dp, vertical = 4.dp))
                }
                if (view.archived.isNotEmpty() && filter == FILTER_ALL && needle.isEmpty()) item(key = "archived") {
                    ArchivedRow(view.archived.size, { open(Above.Archived) })
                }
                unreachable(view)
                if (bots.isNotEmpty()) {
                    item(key = "bots-label") { SectionLabel("Bots") }
                    items(bots, key = { "bot-${it.key}" }) { bot ->
                        BotRow(bot, home, now, several) {
                            if (bot.available) open(Above.Bot(bot.computer, bot.bot.id, bot.bot.name))
                            else { keyboard?.hide(); note = "${bot.computerName} is offline. Its bots open when it’s back." }
                        }
                    }
                    item(key = "threads-label") { SectionLabel("Threads") }
                }
                when {
                    shown.isEmpty() && view.loading -> item(key = "loading") { SkeletonRows(6) }
                    shown.isEmpty() && view.threads.isEmpty() -> item(key = "empty") {
                        BrandEmpty("What should we build?", "Start a thread in any project on any of your computers.",
                            action = "New thread", onAction = newThread)
                    }
                    shown.isEmpty() -> item(key = "none") {
                        Text(if (needle.isNotEmpty()) "No threads match." else "Nothing here.", style = Mousse.type.callout,
                            color = Mousse.colors.textSecondary, modifier = Modifier.padding(MousseTokens.space5))
                    }
                }
                items(shown, key = { it.key }) { row ->
                    val selecting = selected.isNotEmpty()
                    val toggle = { if (row.key in selected) selected.remove(row.key) else selected.add(row.key); Unit }
                    SwipeAction("Archive", MousseIcons.archive, enabled = row.available && !selecting, onSwipe = {
                        if (row.activity == "Working") asking = row else archive(row, false)
                    }) { action ->
                        ThreadRow(row, now, several, selected = row.key in selected, modifier = action,
                            onClick = {
                                when {
                                    selecting -> toggle()
                                    row.available -> openThread(row)
                                    else -> note = "${row.computerName} is offline. Its threads open when it’s back."
                                }
                            },
                            onLongClick = toggle,
                        )
                    }
                }
            }
        }
        Column(Modifier.align(Alignment.BottomEnd).padding(MousseTokens.space4), horizontalAlignment = Alignment.End) {
            note?.let { text ->
                LaunchedEffect(text) { delay(3500); note = null }
                Text(text, style = Mousse.type.footnote, color = Mousse.colors.text,
                    modifier = Modifier.padding(bottom = MousseTokens.space3).fillMaxWidth()
                        .lit(MousseShapes.card, Mousse.colors.elevated).padding(horizontal = 14.dp, vertical = 10.dp))
            }
            if (selected.isEmpty()) MousseFab(MousseIcons.plus, "New thread", newThread)
        }
    }
    asking?.let { row ->
        MousseSheet("Archive while it works?", { asking = null },
            subtitle = "“${row.title}” is working on ${row.computerName}. Archiving stops it.") {
            Row(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space5, vertical = MousseTokens.space2)) {
                MousseButton("Cancel", { asking = null }, Modifier.weight(1f))
                Spacer(Modifier.width(MousseTokens.space2))
                MousseButton("Archive", { asking = null; archive(row, true) }, Modifier.weight(1f), kind = ButtonKind.Danger)
            }
        }
    }
}

/** Swipe a row toward the start for its action; the row springs back and moves when its computer confirms. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SwipeAction(
    label: String,
    icon: MousseIcon,
    enabled: Boolean,
    onSwipe: () -> Unit,
    content: @Composable (row: Modifier) -> Unit,
) {
    if (!enabled) {
        content(Modifier)
        return
    }
    // TalkBack can't swipe a row: the row offers the same action itself, on its own node (where TalkBack lists actions).
    val action = Modifier.semantics { customActions = listOf(CustomAccessibilityAction(label) { onSwipe(); true }) }
    val state = rememberSwipeToDismissBoxState(confirmValueChange = { value ->
        if (value == SwipeToDismissBoxValue.EndToStart) onSwipe()
        false
    })
    SwipeToDismissBox(
        state,
        enableDismissFromStartToEnd = false,
        backgroundContent = {
            Row(Modifier.fillMaxSize().background(Mousse.colors.pressed).padding(horizontal = MousseTokens.space5),
                verticalAlignment = Alignment.CenterVertically) {
                Spacer(Modifier.weight(1f))
                Icon(icon, Mousse.colors.textSecondary, size = 20.dp)
                Spacer(Modifier.width(8.dp))
                Text(label, style = Mousse.type.subhead, color = Mousse.colors.textSecondary)
            }
        },
    ) { Box(Modifier.background(Mousse.colors.canvas)) { content(action) } }
}

/** What a thread is doing, in the core's words: the mark and the line desktop shows. */
private fun statusLine(row: MobileHomeThread, now: Long): Pair<ThreadStatus, String>? {
    val status = threadStatus(row.activity) ?: return null
    val text = when (row.activity) {
        "Working" -> row.since?.let { "Working ${spanOf(it, now)}" } ?: "Working"
        else -> status.label
    }
    return status to text
}

@Composable
internal fun ThreadRow(
    row: MobileHomeThread,
    now: Long,
    several: Boolean,
    selected: Boolean = false,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
    onLongClick: (() -> Unit)? = null,
) {
    val c = Mousse.colors
    val status = statusLine(row, now)
    val where = listOfNotNull(row.project ?: "No project", row.computerName.takeIf { several }).joinToString(" · ")
    ChatRow(
        title = row.title,
        modifier = modifier,
        avatar = { ProjectAvatar(row.monogram, row.hue.toInt().takeIf { row.project != null }) },
        time = ageOf(row.updated, now),
        timeAccent = row.unread,
        dimmed = !row.available,
        selected = selected,
        label = listOfNotNull(row.title, status?.second, where, if (row.pinned) "pinned" else null, if (row.unread) "unread" else null,
            if (!row.available) "${row.computerName} offline" else null).joinToString(", "),
        line = {
            if (status != null && row.available) {
                StatusMark(status.first)
                Spacer(Modifier.width(5.dp))
                Text(status.second, style = Mousse.type.callout, color = status.first.tone.color(), maxLines = 1)
                Text(" · ", style = Mousse.type.callout, color = c.textMuted)
            }
            // The thread's chosen model, as its provider's mark (desktop's row details); none until one is chosen.
            if (row.provider != null || row.model != null) {
                Icon(providerIcon(row.provider, row.model), c.textSecondary, size = 14.dp)
                Spacer(Modifier.width(5.dp))
            }
            RowLine(where)
        },
        trailing = {
            if (row.pinned) Icon(MousseIcons.pin, c.textMuted, size = 16.dp)
            if (row.unread) {
                if (row.pinned) Spacer(Modifier.width(6.dp))
                UnreadBadge(null)
            }
        },
        onClick = onClick,
        onLongClick = onLongClick,
    )
}

@Composable
private fun SelectionActions(view: MobileHomeView, home: MobileHome, selected: MutableList<String>) {
    val rows = view.threads.filter { it.key in selected && it.available }
    val scope = LocalHomeWrites.current
    val allPinned = rows.isNotEmpty() && rows.all { it.pinned }
    SelectionBar(selected.size, { selected.clear() }) {
        IconButton(MousseIcons.pin, if (allPinned) "Unpin" else "Pin", {
            scope.launch { rows.forEach { home.setPinned(it.computer, it.id, !allPinned) } }
            selected.clear()
        }, tint = Mousse.colors.text, enabled = rows.isNotEmpty())
        if (rows.any { it.unread }) IconButton(MousseIcons.check, "Mark read", {
            scope.launch { rows.filter { it.unread }.forEach { home.markSeen(it.computer, it.id) } }
            selected.clear()
        }, tint = Mousse.colors.text)
        IconButton(MousseIcons.archive, "Archive", {
            // A working thread is not archived from a batch: it would stop. Swipe it to be asked.
            scope.launch { rows.filter { it.activity != "Working" }.forEach { home.setArchived(it.computer, it.id, true, false) } }
            selected.clear()
        }, tint = Mousse.colors.text, enabled = rows.any { it.activity != "Working" })
    }
}

@Composable
internal fun BotRow(bot: MobileHomeBot, home: MobileHome, now: Long, several: Boolean, onClick: () -> Unit) {
    val c = Mousse.colors
    val row = bot.bot
    val picture = rememberHomeBotPicture(home, bot)
    val line = when {
        row.needsOwner || row.state == "needs_you" || row.state == "stuck" -> (row.status ?: "Needs you") to Tone.Warning
        row.state == "working" -> (row.status ?: "Working…") to Tone.Accent
        row.lastText != null -> ((if (row.lastFromOwner) "You: " else "") + row.lastText) to Tone.Neutral
        else -> (row.description ?: "") to Tone.Neutral
    }
    ChatRow(
        title = row.name,
        avatar = { BotFace(row, picture, 48.dp, motion = if (bot.available) FaceMotion.Blink else FaceMotion.Still) },
        time = row.lastAt?.let { ageOf(it, now) },
        timeAccent = row.unread > 0u,
        dimmed = !bot.available,
        label = listOfNotNull(row.name, line.first, bot.computerName.takeIf { several },
            if (row.unread > 0u) "${row.unread} unread" else null).joinToString(", "),
        line = {
            RowLine(line.first, line.second.color())
            if (several) {
                Text(" · ${bot.computerName}", style = Mousse.type.callout, color = c.textMuted, maxLines = 1)
            }
        },
        trailing = { if (row.unread > 0u) UnreadBadge(row.unread.toInt()) },
        onClick = onClick,
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun BotsTab(view: MobileHomeView, home: MobileHome, query: String, setQuery: (String) -> Unit, open: (MobileHomeBot) -> Unit) {
    val now = rememberNow()
    val several = view.computers.count { it.kind != ComputerStatusKind.ACCESS_DENIED } > 1
    val needle = query.trim().lowercase()
    val bots = view.bots.filter {
        needle.isEmpty() || it.bot.name.lowercase().contains(needle) || it.computerName.lowercase().contains(needle)
    }
    var refreshing by remember { mutableStateOf(false) }
    if (refreshing) LaunchedEffect(Unit) { delay(1500); refreshing = false }
    var note by remember { mutableStateOf<String?>(null) }
    val keyboard = LocalSoftwareKeyboardController.current
    PullToRefreshBox(refreshing, onRefresh = { refreshing = true; home.refresh() }, Modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = MousseTokens.space6)) {
            item(key = "search") {
                SearchField(query, setQuery, "Search bots", Modifier.padding(horizontal = MousseTokens.space4, vertical = MousseTokens.space2))
            }
            unreachable(view, bots = true)
            when {
                bots.isEmpty() && view.botsLoading -> item(key = "loading") { SkeletonRows(4) }
                bots.isEmpty() && view.bots.isEmpty() -> item(key = "empty") {
                    BrandEmpty("No bots yet", view.botsReason ?: "Bots your computers share with this phone show up here.", art = {
                        BotFace(mascot, null, 88.dp)
                    })
                }
                bots.isEmpty() -> item(key = "none") {
                    Text("No bots match.", style = Mousse.type.callout, color = Mousse.colors.textSecondary, modifier = Modifier.padding(MousseTokens.space5))
                }
            }
            items(bots, key = { it.key }) { bot ->
                BotRow(bot, home, now, several) {
                    if (bot.available) open(bot) else { keyboard?.hide(); note = "${bot.computerName} is offline. Its bots open when it’s back." }
                }
            }
            note?.let { text ->
                item(key = "note") {
                    LaunchedEffect(text) { delay(3500); note = null }
                    SheetNote(text)
                }
            }
        }
    }
}

/** The clay mascot for empty bot lists: the Mousse bot in its idle pose. */
private val mascot = uniffi.mousse_mobile_core.MobileBotRow(
    id = "mascot", name = "Mousse", colour = 0x9150ffu,
    appearance = """{"kind":"mousse","colour":"purple","eyes":"round","accessory":"none"}""",
    faceLayers = listOf("mousse-idle-body-purple.webp", "mousse-idle-eyes-round-white.webp"),
    description = null, status = null, state = "idle", lastOutcome = null, faceDrawn = false,
)

/** A bot's own picture through the home, in the bounded picture cache, as `rememberBotPicture` reads it in a chat. */
@Composable
private fun rememberHomeBotPicture(home: MobileHome, bot: MobileHomeBot): android.graphics.Bitmap? {
    val row = bot.bot
    val key = listOf("botFace", bot.computer, row.id, row.appearance)
    var bitmap by remember(key) { mutableStateOf(pictureCache.get(key)) }
    LaunchedEffect(key, row.faceDrawn, bot.available) {
        if (bitmap != null || row.faceDrawn || !bot.available) return@LaunchedEffect
        val bytes = home.face(bot.computer, row.id) ?: return@LaunchedEffect
        val decoded = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Default) { thumbnail(bytes) } ?: return@LaunchedEffect
        cachePicture(key, decoded)
        bitmap = decoded
    }
    return bitmap
}

@Composable
private fun ArchivedScreen(view: MobileHomeView, home: MobileHome, back: () -> Unit, openThread: (MobileHomeThread) -> Unit) {
    val now = rememberNow()
    val several = view.computers.count { it.kind != ComputerStatusKind.ACCESS_DENIED } > 1
    val scope = LocalHomeWrites.current
    var note by remember { mutableStateOf<String?>(null) }
    Screen {
        DetailBar("Archived", back)
        LazyColumn(Modifier.fillMaxSize(), contentPadding = listPadding()) {
            if (view.archived.isEmpty()) item { StateView(MousseIcons.archive, "Nothing archived") }
            items(view.archived, key = { it.key }) { row ->
                SwipeAction("Unarchive", MousseIcons.archive, enabled = row.available, onSwipe = {
                    scope.launch { home.setArchived(row.computer, row.id, false, false)?.let { note = it.reason } }
                }) { action ->
                    ThreadRow(row, now, several, modifier = action, onClick = {
                        if (row.available) openThread(row) else note = "${row.computerName} is offline."
                    })
                }
            }
            note?.let { text ->
                item(key = "note") {
                    LaunchedEffect(text) { delay(3500); note = null }
                    SheetNote(text)
                }
            }
        }
    }
}
