package work.mousse.mobile

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import uniffi.mousse_mobile_core.CallFailureKind
import uniffi.mousse_mobile_core.ComputerStatusKind
import uniffi.mousse_mobile_core.MobileSessions
import uniffi.mousse_mobile_core.MobileThreadList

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

    Column(Modifier.windowInsetsPadding(WindowInsets.safeDrawing)) {
        if (selected != null) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                TextButton(onClick = back) { Text("Back") }
                val title = when {
                    botId != null -> botName
                    showingBots -> "Bots"
                    threadId != null -> threadTitle
                    else -> computer?.name ?: "Threads"
                }
                Text(title, style = MaterialTheme.typography.headlineSmall)
            }
            val identity = selected
            val thread = threadId
            if (computer != null && thread == null && !showingBots) {
                ForgetComputerButton(sessions, computer) { selected = null }
            }
            if (identity != null && showingBots) {
                BotsScreen(sessions, identity, botId, botName) {
                    botId = it.id
                    botName = it.name
                }
            } else if (identity != null && thread != null) {
                ThreadScreen(sessions, identity, thread, computer?.name.orEmpty())
            } else computer?.let {
                Threads(sessions, it.identity, openBots = { showingBots = true }, newThread = { creatingThread = true }) { id, title ->
                    threadTitle = title
                    threadId = id
                }
            }
        } else {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    "Computers",
                    modifier = Modifier.weight(1f).padding(horizontal = 16.dp),
                    style = MaterialTheme.typography.headlineSmall,
                )
                TextButton(onClick = pair) { Text("Pair a computer") }
            }
            LazyColumn {
                if (statuses.computers.isEmpty()) item { ListRow("No paired computers") }
                items(statuses.computers, key = { it.identity }) { item ->
                    ListRow(
                        item.name, item.kind.label, modifier = Modifier.clickable { selected = item.identity },
                    )
                }
            }
        }
    }
}

@Composable
private fun Threads(sessions: MobileSessions, identity: String, openBots: () -> Unit, newThread: () -> Unit, open: (String, String) -> Unit) {
    val core = LocalCoreObjects.current
    var state by remember(identity) { mutableStateOf<MobileThreadList?>(null) }
    var fault by remember(identity) { mutableStateOf<String?>(null) }
    LaunchedEffect(sessions, identity) {
        try {
            val watcher = core.lists(sessions, identity)
            try {
                var current = watcher.current()
                while (true) {
                    state = current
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
        }
    }
    val current = state
    LazyColumn {
        item { ListRow("New thread", modifier = Modifier.clickable(onClick = newThread)) }
        item { ListRow("Bots", modifier = Modifier.clickable(onClick = openBots)) }
        when {
            fault != null -> item { ListRow(fault.orEmpty()) }
            current?.failure != null -> item { ListRow(current.reason ?: current.failure?.label.orEmpty()) }
            current?.loaded != true -> item { ListRow("Loading threads…") }
            current.threads.isEmpty() -> item { ListRow("No threads") }
        }
        if (current != null) items(current.threads, key = { it.id }) { thread ->
            ListRow(thread.title, thread.project ?: "No project", thread.activity.takeIf { current.failure == null },
                Modifier.clickable { open(thread.id, thread.title) })
        }
    }
}

@Composable
private fun ListRow(title: String, detail: String? = null, activity: String? = null, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp)) {
        Text(title, style = MaterialTheme.typography.titleMedium)
        detail?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant) }
        activity?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
    }
}

private val ComputerStatusKind.label: String get() = when (this) {
    ComputerStatusKind.ONLINE -> "Connected"
    ComputerStatusKind.CONNECTING -> "Connecting"
    ComputerStatusKind.OFFLINE -> "Offline"
    // Refused at the connection: the computer removed this phone's pairing.
    ComputerStatusKind.ACCESS_DENIED -> "No longer accepts this phone"
    ComputerStatusKind.UPDATE_NEEDED -> "Update needed"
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
