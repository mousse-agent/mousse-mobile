package work.mousse.mobile

import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.*

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun NewThreadSheet(
    sessions: MobileSessions, computer: String, computerName: String,
    dismiss: () -> Unit, opened: (MobileThreadRow) -> Unit,
) {
    val core = LocalCoreObjects.current
    val start = remember(sessions, computer) { core.threadStart(sessions, computer) }
    val scope = rememberCoroutineScope()
    var choices by remember { mutableStateOf<MobileProjectChoices?>(null) }
    var creating by remember { mutableStateOf(false) }
    var failure by remember { mutableStateOf<MobileActionFailure?>(null) }
    LaunchedEffect(start) { choices = start.projects() }

    fun create(project: String?) {
        if (creating) return
        creating = true
        failure = null
        scope.launch {
            try {
                val result = start.create(project)
                failure = result.failure
                result.thread?.let(opened)
            } finally {
                creating = false
            }
        }
    }

    ModalBottomSheet(onDismissRequest = { if (!creating) dismiss() }) {
        Text("New thread", Modifier.padding(horizontal = MousseSpacing.inset), style = MaterialTheme.typography.titleLarge)
        Text("Run on $computerName", Modifier.padding(horizontal = MousseSpacing.inset))
        val current = choices
        val issue = failure ?: current?.failure
        issue?.let { Text(it.reason, Modifier.padding(20.dp)) }
        if (creating || current == null) {
            Text(if (creating) "Creating thread…" else "Loading projects…", Modifier.padding(20.dp))
        }
        if (current != null && current.failure == null) {
            val canCreate = !creating && issue?.kind != CallFailureKind.MAY_HAVE_HAPPENED
            LazyColumn(Modifier.heightIn(max = 420.dp)) {
                item { TextButton(enabled = canCreate, onClick = { create(null) }) { Text("No project") } }
                items(current.projects, key = { it.id }) { project ->
                    TextButton(enabled = canCreate, onClick = { create(project.id) }) { Text(project.name) }
                }
            }
        }
    }
}
