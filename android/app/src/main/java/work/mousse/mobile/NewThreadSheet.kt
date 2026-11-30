package work.mousse.mobile

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.*

/** Desktop's new-thread choice on a phone: pick a project on this computer (or none) and the thread opens. */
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

    MousseSheet("New thread", { if (!creating) dismiss() }, subtitle = "Run on $computerName") {
        val current = choices
        val issue = failure ?: current?.failure
        issue?.let { SheetNote(it.reason, tone = Tone.Danger) }
        if (creating) {
            Row(Modifier.padding(horizontal = MousseTokens.space5, vertical = MousseTokens.space2), verticalAlignment = Alignment.CenterVertically) {
                Spinner(16.dp, Mousse.colors.accent)
                Spacer(Modifier.width(MousseTokens.space2))
                Text("Creating thread…", style = Mousse.type.callout, color = Mousse.colors.textSecondary)
            }
        } else if (current == null) {
            androidx.compose.foundation.layout.Column(Modifier.semantics { contentDescription = "Loading projects…" }) {
                SkeletonRows(4, leading = false)
            }
        }
        if (current != null && current.failure == null) {
            val canCreate = !creating && issue?.kind != CallFailureKind.MAY_HAVE_HAPPENED
            LazyColumn(Modifier.fillMaxWidth().heightIn(max = 420.dp)) {
                item { ChoiceRow("No project", { create(null) }, enabled = canCreate, icon = MousseIcons.chat) }
                items(current.projects, key = { it.id }) { project ->
                    ChoiceRow(project.name, { create(project.id) }, enabled = canCreate, icon = MousseIcons.folder)
                }
            }
        }
    }
}
