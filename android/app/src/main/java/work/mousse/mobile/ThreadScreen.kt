package work.mousse.mobile

import androidx.compose.foundation.background

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.saveable.rememberSaveable
import uniffi.mousse_mobile_core.MobileWorkspace
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import uniffi.mousse_mobile_core.MobileComposer
import uniffi.mousse_mobile_core.MobileThreadMedia
import uniffi.mousse_mobile_core.MobileConversation
import uniffi.mousse_mobile_core.MobileMessage
import uniffi.mousse_mobile_core.MobileSessions
import uniffi.mousse_mobile_core.heldHostRows
import uniffi.mousse_mobile_core.MobileThread

@Composable
internal fun ThreadScreen(sessions: MobileSessions, computer: String, thread: String, computerName: String = "") {
    val workspace = remember(sessions, computer, thread) { MobileWorkspace(sessions, computer, thread) }
    var showingFiles by rememberSaveable(computer, thread) { mutableStateOf(false) }
    if (showingFiles) {
        WorkspaceFilesScreen(workspace) { showingFiles = false }
        return
    }
    var state by remember(computer, thread) { mutableStateOf<MobileConversation?>(null) }
    var watcher by remember(computer, thread) { mutableStateOf<MobileThread?>(null) }
    var failed by remember(computer, thread) { mutableStateOf(false) }
    LaunchedEffect(sessions, computer, thread) {
        try {
            val reader = MobileThread(sessions, computer, thread)
            watcher = reader
            try {
                var current = reader.current()
                while (true) {
                    state = current
                    current = reader.next(current.revision)
                }
            } finally {
                watcher = null
                reader.stop()
                reader.destroy()
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            failed = true
        }
    }
    val composer = remember(sessions, computer, thread) { MobileComposer(sessions, computer, thread) }
    val media = remember(sessions, computer, thread) { MobileThreadMedia(sessions, computer, thread) }
    var expanded by remember(computer, thread) { mutableStateOf<String?>(null) }
    var fullText by remember(computer, thread) { mutableStateOf<String?>(null) }
    var textMissing by remember(computer, thread) { mutableStateOf(false) }
    val current = state
    val confirmed = remember(current?.messages) { current?.messages.orEmpty().flatMap { it.sendKeys } }
    val outgoing = rememberOutgoing(composer, confirmed)
    val transcript = rememberLazyListState()
    LaunchedEffect(outgoing.lastOrNull()?.id) {
        if (outgoing.isNotEmpty()) {
            if (current?.viewingHistory == true) watcher?.latest()
            transcript.scrollToItem(0)
        }
    }
    val controls = remember(watcher) { watcher?.controls() }
    Column(Modifier.fillMaxWidth()) {
        if (computerName.isNotEmpty()) Text(computerName, Modifier.padding(horizontal = 16.dp), style = MaterialTheme.typography.labelMedium)
        TextButton(onClick = { showingFiles = true }) { Text("Files") }
        current?.failure?.let { Text(current.reason ?: it.label, Modifier.padding(16.dp)) }
        if (current?.working == true) Text("Working…", Modifier.padding(16.dp))
        if (current?.hasEarlier == true || current?.viewingHistory == true) {
            Row {
                if (current.hasEarlier) TextButton(onClick = { watcher?.earlier() }) { Text("Load earlier messages") }
                Spacer(Modifier.weight(1f))
                if (current.viewingHistory) TextButton(onClick = { watcher?.latest() }) { Text("Back to latest") }
            }
        }
        when {
            failed -> Text("Couldn’t open this thread.", Modifier.padding(16.dp))
            current == null || (!current.loaded && current.failure == null) ->
                Text("Loading conversation…", Modifier.padding(16.dp))
            current.loaded && current.messages.isEmpty() && outgoing.isEmpty() && !current.hasEarlier ->
                Text("No messages", Modifier.padding(16.dp))
        }
        if (current != null) {
            val rows = remember(current.messages, outgoing) {
                val held = heldHostRows(current.messages.map { it.sendKeys }, outgoing).toHashSet()
                current.messages.filterIndexed { index, _ -> index.toUInt() !in held }.asReversed()
            }
            LazyColumn(modifier = Modifier.weight(1f), reverseLayout = true, state = transcript) {
                items(outgoing.asReversed(), key = { it.id }) { OutgoingMessage(it) }
                if (controls != null) item { ThreadControls(controls, current) }
                itemsIndexed(rows) { index, row ->
                    LaunchedEffect(row.id) {
                        if (row.sendKeys.isNotEmpty()) sendTrace("host row composed")
                    }
                    val isExpanded = expanded == row.id
                    MessageRow(row, if (isExpanded) fullText ?: row.text else row.text) {
                        if (row.shortened) {
                            TextButton(onClick = {
                                expanded = if (isExpanded) null else row.id
                                fullText = null
                                textMissing = false
                            }) { Text(if (isExpanded) "Show less" else "Show more") }
                            if (isExpanded && fullText == null) {
                                Text(if (textMissing) "Couldn’t load the full message." else "Loading message…")
                                LaunchedEffect(row.id) {
                                    fullText = media.fullText(row.id, rows.getOrNull(index + 1)?.id, rows.getOrNull(index - 1)?.id)
                                    textMissing = fullText == null
                                }
                            }
                        }
                        row.media.forEach { ThreadPicture(media, computer, thread, row.id, it) }
                        if ((row.step == null || row.outcome != null) && row.text.isNotEmpty()) CopyButton {
                            // A shortened row copies the whole message, never the phone's excerpt.
                            if (!row.shortened) row.text
                            else media.fullText(row.id, rows.getOrNull(index + 1)?.id, rows.getOrNull(index - 1)?.id)
                        }
                    }
                }
                if (current.hasEarlier) item {
                    LaunchedEffect(current.viewingHistory) {
                        if (!current.viewingHistory && current.messages.isNotEmpty()) watcher?.earlier()
                    }
                }
            }
            if (current.loaded) ThreadComposer(composer, current.working, controls, current.runId, settings = current, computer = computer)
        }
    }
}

private val inline = Regex("\\*\\*([^*]+)\\*\\*|`([^`]+)`")

@Composable
private fun MessageRow(row: MobileMessage, text: String, details: @Composable () -> Unit) {
    val palette = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth().padding(horizontal = MousseSpacing.inset, vertical = 4.dp)
        .background(if (row.role == "user") palette.primaryContainer else palette.surface, MousseSpacing.bubble)
        .padding(horizontal = MousseSpacing.inset, vertical = MousseSpacing.small)) {
        val label = row.step ?: when (row.role) {
            "user" -> "You"
            "assistant" -> "Mousse"
            else -> "System"
        }
        Text(label, style = MaterialTheme.typography.labelMedium)
        SelectionContainer {
            Column {
                text.split("```").forEachIndexed { index, block ->
                    if (block.isNotEmpty() && index % 2 == 1) {
                        Text(block.substringAfter('\n'), Modifier.horizontalScroll(rememberScrollState()), fontFamily = FontFamily.Monospace)
                        CopyButton("Copy code") { block.substringAfter('\n').removeSuffix("\n") }
                    } else if (block.isNotEmpty()) {
                        Text(buildAnnotatedString {
                            var end = 0
                            for (match in inline.findAll(block)) {
                                append(block.substring(end, match.range.first))
                                val bold = match.groups[1]?.value
                                val style = if (bold != null) SpanStyle(fontWeight = FontWeight.Bold) else SpanStyle(fontFamily = FontFamily.Monospace)
                                withStyle(style) { append(bold ?: match.groupValues[2]) }
                                end = match.range.last + 1
                            }
                            append(block.substring(end))
                        })
                    }
                }
            }
        }
        details()
    }
}
