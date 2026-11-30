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
import uniffi.mousse_mobile_core.MobileLists
import uniffi.mousse_mobile_core.MobileSessions
import uniffi.mousse_mobile_core.MobileThreadList

@Composable
internal fun ComputerListsScreen(sessions: MobileSessions, pair: () -> Unit) {
    var statuses by remember(sessions) { mutableStateOf(sessions.statuses()) }
    var selected by rememberSaveable { mutableStateOf<String?>(null) }
    LaunchedEffect(sessions) {
        while (true) statuses = sessions.nextStatuses(statuses.revision)
    }
    val computer = statuses.computers.find { it.identity == selected }
    BackHandler(selected != null) { selected = null }

    Column(Modifier.windowInsetsPadding(WindowInsets.safeDrawing)) {
        if (selected != null) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                TextButton(onClick = { selected = null }) { Text("Back") }
                Text(computer?.name ?: "Threads", style = MaterialTheme.typography.headlineSmall)
            }
            computer?.let { Threads(sessions, it.identity) }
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
private fun Threads(sessions: MobileSessions, identity: String) {
    var state by remember(identity) { mutableStateOf<MobileThreadList?>(null) }
    var fault by remember(identity) { mutableStateOf<String?>(null) }
    LaunchedEffect(sessions, identity) {
        try {
            val watcher = MobileLists(sessions, identity)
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
        when {
            fault != null -> item { ListRow(fault.orEmpty()) }
            current?.failure != null -> item { ListRow(current.reason ?: current.failure?.label.orEmpty()) }
            current?.loaded != true -> item { ListRow("Loading threads…") }
            current.threads.isEmpty() -> item { ListRow("No threads") }
        }
        if (current != null) items(current.threads, key = { it.id }) { thread ->
            ListRow(thread.title, thread.project ?: "No project", thread.activity.takeIf { current.failure == null })
        }
    }
}

@Composable
private fun ListRow(title: String, detail: String? = null, activity: String? = null, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp)) {
        Text(title, style = MaterialTheme.typography.bodyLarge)
        detail?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant) }
        activity?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
    }
}

private val ComputerStatusKind.label: String get() = when (this) {
    ComputerStatusKind.ONLINE -> "Connected"
    ComputerStatusKind.CONNECTING -> "Connecting"
    ComputerStatusKind.OFFLINE -> "Offline"
    ComputerStatusKind.ACCESS_DENIED -> "Access denied"
    ComputerStatusKind.UPDATE_NEEDED -> "Update needed"
}

private val CallFailureKind.label: String get() = when (this) {
    CallFailureKind.CONNECTING -> "Connecting"
    CallFailureKind.OFFLINE -> "Offline"
    CallFailureKind.BUSY -> "Busy"
    CallFailureKind.DID_NOT_ANSWER -> "Didn’t answer"
    CallFailureKind.ACCESS_DENIED -> "Access denied"
    CallFailureKind.UPDATE_NEEDED -> "Update needed"
    CallFailureKind.MAY_HAVE_HAPPENED -> "May have happened"
}
