package work.mousse.mobile

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.rememberTopAppBarState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import uniffi.mousse_mobile_core.CallFailureKind
import uniffi.mousse_mobile_core.ComputerStatus
import uniffi.mousse_mobile_core.ComputerStatusKind
import uniffi.mousse_mobile_core.MobileSessions
import uniffi.mousse_mobile_core.MobileThreadList
import uniffi.mousse_mobile_core.MobileThreadRow

/** Where the lists open. The app starts on the computer list; demo mode can start deeper. */
internal data class ListsStart(
    val computer: String? = null,
    val thread: String? = null,
    val threadTitle: String = "",
    val bots: Boolean = false,
    val bot: String? = null,
    val botName: String = "",
    val newThread: Boolean = false,
)

@Composable
internal fun ComputerListsScreen(sessions: MobileSessions, pair: () -> Unit, start: ListsStart = ListsStart()) {
    var statuses by remember(sessions) { mutableStateOf(sessions.statuses()) }
    var selected by rememberSaveable { mutableStateOf(start.computer) }
    var threadId by rememberSaveable { mutableStateOf(start.thread) }
    var threadTitle by rememberSaveable { mutableStateOf(start.threadTitle) }
    var creatingThread by rememberSaveable { mutableStateOf(start.newThread) }
    var showingBots by rememberSaveable { mutableStateOf(start.bots) }
    var botId by rememberSaveable { mutableStateOf(start.bot) }
    var botName by rememberSaveable { mutableStateOf(start.botName) }
    LaunchedEffect(sessions) {
        while (true) statuses = sessions.nextStatuses(statuses.revision)
    }
    val computer = statuses.computers.find { it.identity == selected }
    val back = {
        when {
            botId != null -> botId = null
            showingBots -> showingBots = false
            threadId != null -> threadId = null
            else -> selected = null
        }
    }
    BackHandler(selected != null, onBack = back)
    if (creatingThread && computer != null) {
        NewThreadSheet(sessions, computer.identity, computer.name, { creatingThread = false }) { thread ->
            threadId = thread.id
            threadTitle = thread.title
            creatingThread = false
        }
    }

    val destination = Destination(selected, threadId, threadTitle, showingBots, botId, botName)
    val reduceMotion = Mousse.reduceMotion
    AnimatedContent(
        targetState = destination,
        contentKey = { listOf(it.computer, it.thread, it.bots, it.bot) },
        transitionSpec = {
            if (reduceMotion) fadeIn(tween(0)) togetherWith fadeOut(tween(0))
            else {
                val forward = targetState.depth > initialState.depth
                (fadeIn(tween(180)) + slideInHorizontally(tween(220)) { if (forward) it / 8 else -it / 8 }) togetherWith fadeOut(tween(120))
            }
        },
        label = "Screens",
    ) { shown ->
        val identity = shown.computer
        val owner = statuses.computers.find { it.identity == identity }
        when {
            identity == null -> ComputersScreen(statuses.computers, pair) { selected = it.identity }
            shown.bots -> BotsScreen(sessions, identity, owner?.name.orEmpty(), shown.bot, shown.botName, back) {
                botId = it.id
                botName = it.name
            }
            // A thread link in it opens that thread over it; Back comes back (ThreadLinks.kt).
            shown.thread != null -> ThreadLinkHost(sessions, identity) {
                ThreadScreen(sessions, identity, shown.thread, shown.title, owner, back, newThread = { creatingThread = true })
            }
            else -> ThreadsScreen(sessions, identity, owner, back, openBots = { showingBots = true }, newThread = { creatingThread = true }) { id, title ->
                threadTitle = title
                threadId = id
            }
        }
    }
}

/** Where the person is; each screen keeps its own while it animates out. */
private data class Destination(
    val computer: String?,
    val thread: String?,
    val title: String,
    val bots: Boolean,
    val bot: String?,
    val botName: String,
) {
    val depth: Int get() = when {
        computer == null -> 0
        bot != null -> 3
        bots || thread != null -> 2
        else -> 1
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ComputersScreen(computers: List<ComputerStatus>, pair: () -> Unit, open: (ComputerStatus) -> Unit) {
    LaunchedEffect(Unit) { Speed.coldStartMark("home shown") }
    val scroll = TopAppBarDefaults.exitUntilCollapsedScrollBehavior(rememberTopAppBarState())
    Screen(Modifier.nestedScroll(scroll.nestedScrollConnection)) {
        LargeTitleBar("Computers", scroll) {
            IconButton(MousseIcons.plus, "Pair a computer", pair, tint = Mousse.colors.accentText)
        }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = listPadding()) {
            if (computers.isEmpty()) item {
                StateView(
                    MousseIcons.computer, "No paired computers",
                    "Pair this phone with Mousse on your computer to open its threads here.",
                    action = "Pair a computer", onAction = pair,
                )
            }
            cardItems(computers, key = { it.identity }) { computer ->
                ListRow(
                    computer.name,
                    onClick = { open(computer) },
                    leading = { IconTile(MousseIcons.computer) },
                    detail = { StatusChip(computer.kind.label, computer.kind.tone) },
                    trailing = { Chevron() },
                )
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ThreadsScreen(
    sessions: MobileSessions,
    identity: String,
    computer: ComputerStatus?,
    back: () -> Unit,
    openBots: () -> Unit,
    newThread: () -> Unit,
    open: (String, String) -> Unit,
) {
    val core = LocalCoreObjects.current
    var state by remember(identity) { mutableStateOf<MobileThreadList?>(null) }
    var fault by remember(identity) { mutableStateOf<String?>(null) }
    var attempt by remember(identity) { mutableIntStateOf(0) }
    var refreshing by remember(identity) { mutableStateOf(false) }
    LaunchedEffect(sessions, identity, attempt) {
        fault = null
        try {
            val watcher = core.lists(sessions, identity)
            try {
                var current = watcher.current()
                while (true) {
                    state = current
                    if (current.loaded || current.failure != null) refreshing = false
                    if (current.loaded) Speed.coldStartMark("threads shown", last = true)
                    current = watcher.next(current.revision)
                }
            } finally {
                watcher.stop()
                watcher.destroy()
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            fault = "Couldn’t load threads."
            refreshing = false
        }
    }
    if (refreshing) LaunchedEffect(attempt) { delay(4000); refreshing = false }
    val scroll = TopAppBarDefaults.exitUntilCollapsedScrollBehavior(rememberTopAppBarState())
    val current = state
    Screen(Modifier.nestedScroll(scroll.nestedScrollConnection)) {
        LargeTitleBar(computer?.name ?: "Threads", scroll, onBack = back) {
            computer?.let { StatusChip(it.kind.label, it.kind.tone) }
            IconButton(MousseIcons.plus, "New thread", newThread, tint = Mousse.colors.accentText)
        }
        PullToRefreshBox(refreshing, onRefresh = { refreshing = true; attempt++ }, Modifier.fillMaxSize()) {
            LazyColumn(Modifier.fillMaxSize(), contentPadding = listPadding()) {
                cardItems(listOf(Unit), key = { "bots" }) {
                    ListRow(
                        "Bots",
                        onClick = openBots,
                        leading = { IconTile(MousseIcons.mouse) },
                        detail = { Text("Chat with this computer’s bots", style = Mousse.type.footnote, color = Mousse.colors.textSecondary) },
                        trailing = { Chevron() },
                    )
                }
                item(key = "threads-label") { SectionLabel("Threads") }
                when {
                    fault != null -> item {
                        StateView(MousseIcons.alert, fault.orEmpty(), tone = Tone.Danger, action = "Try again", onAction = { attempt++ })
                    }
                    current?.failure != null -> item {
                        val failure = current.failure!!
                        StateView(failure.icon, failure.label, current.reason?.takeIf { it != failure.label }, tone = failure.tone,
                            action = "Try again", onAction = { attempt++ })
                    }
                    current?.loaded != true -> item { SkeletonRows(6, leading = false) }
                    current.threads.isEmpty() -> item { StateView(MousseIcons.chat, "No threads", "Threads started on this computer show up here.", action = "New thread", onAction = newThread) }
                }
                if (current != null && current.failure == null) {
                    cardItems(current.threads, key = { it.id }) { thread ->
                        ThreadRow(thread) { open(thread.id, thread.title) }
                    }
                }
                if (computer != null) item(key = "forget") {
                    Column(Modifier.padding(top = MousseTokens.space6)) {
                        ConnectionAndSpeed(sessions, computer)
                        ForgetComputerButton(sessions, computer, back)
                    }
                }
            }
        }
    }
}

/** Desktop's thread card: project and status on the first line, the title below. */
@Composable
private fun ThreadRow(thread: MobileThreadRow, open: () -> Unit) {
    val c = Mousse.colors
    val status = threadStatus(thread.activity)
    Column(
        Modifier.fillMaxWidth().heightIn(min = 64.dp).clickable(role = Role.Button, onClick = open)
            .padding(horizontal = MousseTokens.space4, vertical = 11.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(MousseIcons.folder, c.textMuted, size = 13.dp)
            Spacer(Modifier.width(5.dp))
            Text(thread.project ?: "No project", style = Mousse.type.footnote, color = c.textSecondary,
                maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            Spacer(Modifier.width(MousseTokens.space2))
            if (status != null) {
                StatusMark(status)
                Spacer(Modifier.width(5.dp))
                Text(status.label, style = Mousse.type.footnote, color = status.tone.color(), maxLines = 1)
            }
            relativeAge(thread.updatedAt)?.let {
                Text(if (status != null) " · $it" else it, style = Mousse.type.footnote, color = c.textMuted, maxLines = 1)
            }
        }
        Spacer(Modifier.size(3.dp))
        Text(thread.title, style = Mousse.type.rowTitle, color = c.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
    }
}

/** The core's activity words, shown with desktop's status marks. */
internal fun threadStatus(activity: String?): ThreadStatus? = when (activity) {
    "Working" -> ThreadStatus("Working", Tone.Running, null)
    "Input" -> ThreadStatus("Needs you", Tone.NeedsYou, MousseIcons.question)
    "Waiting" -> ThreadStatus("Waiting", Tone.Neutral, MousseIcons.info)
    "Paused" -> ThreadStatus("Paused", Tone.Warning, MousseIcons.info)
    "Done" -> ThreadStatus("Done", Tone.Success, MousseIcons.check)
    "Failed" -> ThreadStatus("Failed", Tone.Danger, MousseIcons.alert)
    null -> null
    else -> ThreadStatus(activity, Tone.Neutral, null)
}

internal val ComputerStatusKind.label: String get() = when (this) {
    ComputerStatusKind.ONLINE -> "Connected"
    ComputerStatusKind.CONNECTING -> "Connecting"
    ComputerStatusKind.OFFLINE -> "Offline"
    // Refused at the connection: the computer removed this phone's pairing.
    ComputerStatusKind.ACCESS_DENIED -> "No longer accepts this phone"
    ComputerStatusKind.UPDATE_NEEDED -> "Update needed"
}

internal val ComputerStatusKind.tone: Tone get() = when (this) {
    ComputerStatusKind.ONLINE -> Tone.Success
    ComputerStatusKind.CONNECTING -> Tone.Warning
    ComputerStatusKind.OFFLINE -> Tone.Neutral
    ComputerStatusKind.ACCESS_DENIED, ComputerStatusKind.UPDATE_NEEDED -> Tone.Danger
}

internal val CallFailureKind.label: String get() = when (this) {
    CallFailureKind.CONNECTING -> "Connecting"
    CallFailureKind.OFFLINE -> "Offline"
    CallFailureKind.BUSY -> "Busy"
    CallFailureKind.DID_NOT_ANSWER -> "Didn’t answer"
    CallFailureKind.ACCESS_DENIED -> "Access denied"
    CallFailureKind.UPDATE_NEEDED -> "Update needed"
    CallFailureKind.MAY_HAVE_HAPPENED -> "May have happened"
}

internal val CallFailureKind.tone: Tone get() = when (this) {
    CallFailureKind.CONNECTING, CallFailureKind.BUSY -> Tone.Warning
    CallFailureKind.OFFLINE, CallFailureKind.DID_NOT_ANSWER -> Tone.Neutral
    else -> Tone.Danger
}

internal val CallFailureKind.icon: MousseIcon get() = when (this) {
    CallFailureKind.ACCESS_DENIED -> MousseIcons.lock
    CallFailureKind.UPDATE_NEEDED -> MousseIcons.refresh
    CallFailureKind.OFFLINE, CallFailureKind.DID_NOT_ANSWER, CallFailureKind.CONNECTING -> MousseIcons.offline
    else -> MousseIcons.alert
}
