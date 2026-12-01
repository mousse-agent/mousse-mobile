package work.mousse.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.ComputerStatus
import uniffi.mousse_mobile_core.MobileComposer
import uniffi.mousse_mobile_core.MobileConversation
import uniffi.mousse_mobile_core.MobileMessage
import uniffi.mousse_mobile_core.MobileSessions
import uniffi.mousse_mobile_core.MobileThread
import uniffi.mousse_mobile_core.MobileThreadMedia
import uniffi.mousse_mobile_core.MobileTurnEnd
import uniffi.mousse_mobile_core.MobileWorkspace
import uniffi.mousse_mobile_core.heldHostRows
import uniffi.mousse_mobile_core.quoteLine
import uniffi.mousse_mobile_core.quotedMessage
import uniffi.mousse_mobile_core.sentQuotes

@Composable
internal fun ThreadScreen(
    sessions: MobileSessions,
    computer: String,
    thread: String,
    title: String,
    owner: ComputerStatus?,
    back: () -> Unit,
    newThread: (() -> Unit)? = null,
) {
    val core = LocalCoreObjects.current
    val workspace = remember(sessions, computer, thread) { core.workspace(sessions, computer, thread) }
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
            val reader = core.thread(sessions, computer, thread)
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
    val composer = remember(sessions, computer, thread) { core.composer(sessions, computer, thread) }
    val media = remember(sessions, computer, thread) { core.media(sessions, computer, thread) }
    val pictures = remember(media) { threadMediaReader(media, computer, thread) }
    val applets = remember(sessions, computer, thread) { core.threadApplets(sessions, computer, thread) }
    var expanded by remember(computer, thread) { mutableStateOf<String?>(null) }
    var fullText by remember(computer, thread) { mutableStateOf<String?>(null) }
    var textMissing by remember(computer, thread) { mutableStateOf(false) }
    var openSteps by remember(computer, thread) { mutableStateOf(emptySet<String>()) }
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
    val settings = controls?.let { rememberThreadSettings(it, computer) }
    var settingsOpen by rememberSaveable(computer, thread) { mutableStateOf(false) }
    // The draft's length, for the empty thread's mark; only the mark's drawing reads it.
    val draft = remember(computer, thread) { mutableIntStateOf(0) }
    val empty = current != null && current.loaded && current.messages.isEmpty() && outgoing.isEmpty() &&
        !current.hasEarlier && current.requests.isEmpty() && current.failure == null
    val c = Mousse.colors
    val selection = rememberMessageSelection(computer to thread)
    val voice = rememberReadAloud()
    var replying by remember(computer, thread) { mutableStateOf<ReplyDraft?>(null) }
    var flash by remember(computer, thread) { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    val rows = current?.messages.orEmpty()
    // The selected messages, oldest first, as Copy and Share join them.
    val picked = rows.withIndex().filter { it.value.id in selection.ids }.map { (index, row) ->
        ActionMessage(row.id, row.text, fullText = if (row.shortened) {
            { media.fullText(row.id, rows.getOrNull(index - 1)?.id, rows.getOrNull(index + 1)?.id) }
        } else null)
    }

    DemoMessageActions(
        LocalMessageActionsStart.current,
        rows.filter(::actionable).asReversed().map { ActionMessage(it.id, it.text) }, selection, voice,
    ) { message, words ->
        rows.firstOrNull { it.id == message.id }?.let {
            replying = if (words != null) quoteReply(replyTitle(it), words) else threadReply(replyTitle(it), it.text)
        }
    }

    Screen {
        if (selection.active || selection.textOf != null) MessageSelectionBar(
            selection, picked, voice,
            titleOf = { message -> quoteLine(message.text) },
            reply = { message -> rows.firstOrNull { it.id == message.id }?.let { replying = threadReply(replyTitle(it), message.text) } },
        ) else DetailBar(
            title, back,
            subtitle = {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (current?.working == true) {
                        Spinner(10.dp, c.running)
                        Spacer(Modifier.width(5.dp))
                        Text("Working", style = Mousse.type.caption, color = c.running)
                        if (owner != null) Text(" · ", style = Mousse.type.caption, color = c.textMuted)
                    }
                    if (owner != null) Text(owner.name, style = Mousse.type.caption, color = c.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            },
        ) {
            // An empty thread shows these controls inline; after its first message they live here.
            if (settings != null && current != null && !empty) {
                ThreadSettingsButton(settings, current) { settingsOpen = true }
            }
            IconButton(MousseIcons.folder, "Files", { showingFiles = true })
        }
        current?.failure?.let { failure ->
            Row(
                Modifier.fillMaxWidth().background(failure.tone.color().fade(0.10f)).padding(horizontal = 16.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(failure.icon, failure.tone.color(), size = 16.dp)
                Spacer(Modifier.width(8.dp))
                Text(current.reason ?: failure.label, style = Mousse.type.footnote, color = c.text)
            }
        }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            when {
                failed -> StateView(MousseIcons.alert, "Couldn’t open this thread.", tone = Tone.Danger)
                current == null || (!current.loaded && current.failure == null) -> TranscriptSkeleton()
                empty -> ThreadWelcome(thread, draft, settings, current!!, enabled = true)
            }
            // The welcome takes taps for its controls, so the empty transcript isn't laid over it.
            if (current != null && !empty) {
                val entries = remember(current.messages, outgoing) { transcriptEntries(current.messages, outgoing) }
                // Replies are parsed off the main thread ahead of drawing, newest first.
                LaunchedEffect(current.messages) {
                    MarkdownCache.warm(current.messages.asReversed().asSequence().filter { it.role == "assistant" }.take(80).map { it.text }.toList())
                }
                val streamingId = if (current.working) (entries.firstOrNull() as? Entry.Message)?.row?.takeIf { it.role == "assistant" }?.id else null
                // A reply's quote goes to the message it came from, when that is loaded: the newest earlier one that
                // holds its words.
                fun jump(quote: String, from: MobileMessage) {
                    val before = current.messages.takeWhile { it.id != from.id }.filter { it.notice == null && it.step == null }
                    val target = quotedMessage(quote, before.map { it.text })?.let { before[it.toInt()].id } ?: return
                    val index = entries.indexOfFirst { it is Entry.Message && it.row.id == target }
                    if (index < 0) return
                    val above = (if (current.working) 1 else 0) + (if (controls != null && current.requests.isNotEmpty()) 1 else 0) + outgoing.size
                    scope.launch {
                        transcript.animateScrollToItem(above + index)
                        flash = target
                        delay(1200)
                        flash = null
                    }
                }
                LazyColumn(
                    Modifier.fillMaxSize(), reverseLayout = true, state = transcript,
                    contentPadding = PaddingValues(top = 12.dp, bottom = 8.dp),
                ) {
                    if (current.working) item(key = "working") { WorkingRow() }
                    if (controls != null && current.requests.isNotEmpty()) item(key = "requests") {
                        Box(Modifier.padding(vertical = 6.dp)) { ThreadRequests(controls, current) }
                    }
                    items(outgoing.asReversed(), key = { "out-" + it.id }) { OutgoingMessage(it) }
                    itemsIndexed(entries, key = { _, entry -> entry.key }) { index, entry ->
                        when (entry) {
                            is Entry.Steps -> StepGroup(entry, open = openSteps, live = current.working && entry === entries.first()) {
                                openSteps = if (it in openSteps) openSteps - it else openSteps + it
                            }
                            is Entry.Message -> {
                                val row = entry.row
                                LaunchedEffect(row.id) {
                                    if (row.sendKeys.isNotEmpty()) sendTrace("host row composed")
                                }
                                val isExpanded = expanded == row.id
                                // Your messages in a row sit close together, as in a chat.
                                val grouped = ownMessage(row) && (entries.getOrNull(index + 1) as? Entry.Message)?.row?.let(::ownMessage) == true
                                val shown = if (isExpanded) fullText ?: row.text else row.text
                                val actionable = actionable(row)
                                val pickingText = selection.textOf == row.id
                                SwipeToReply(
                                    enabled = actionable && !selection.active && selection.textOf == null,
                                    onReply = { replying = threadReply(replyTitle(row), shown) },
                                    modifier = Modifier.selectableMessage(
                                        selected = row.id in selection.ids || flash == row.id, selecting = selection.active,
                                        onSelect = { selection.toggle(row.id) }, enabled = actionable && !pickingText,
                                    ),
                                ) {
                                MessageRow(row, shown, streaming = row.id == streamingId, grouped = grouped,
                                    pickingText = pickingText,
                                    onQuote = { words ->
                                        replying = quoteReply(replyTitle(row), words)
                                        selection.textOf = null
                                    },
                                    jump = { quote -> jump(quote, row) }) {
                                    if (row.shortened) {
                                        Text(
                                            if (isExpanded) "Show less" else "Show more",
                                            style = Mousse.type.subhead, color = c.accentText,
                                            modifier = Modifier.heightIn(min = 40.dp).clip(MousseShapes.small)
                                                .clickable(role = Role.Button) {
                                                    expanded = if (isExpanded) null else row.id
                                                    fullText = null
                                                    textMissing = false
                                                }
                                                .padding(vertical = 10.dp),
                                        )
                                        if (isExpanded && fullText == null) {
                                            Text(if (textMissing) "Couldn’t load the full message." else "Loading message…",
                                                style = Mousse.type.footnote, color = c.textSecondary)
                                            LaunchedEffect(row.id) {
                                                fullText = media.fullText(row.id, entry.older, entry.newer)
                                                textMissing = fullText == null
                                            }
                                        }
                                    }
                                    MessageMedia(row.media, pictures, row.id)
                                    MessageApplets(row.applets, applets, row.id)
                                }
                                }
                            }
                        }
                    }
                    if (current.hasEarlier) item(key = "earlier") {
                        LaunchedEffect(current.viewingHistory) {
                            if (!current.viewingHistory && current.messages.isNotEmpty()) watcher?.earlier()
                        }
                        Box(Modifier.fillMaxWidth().padding(vertical = 8.dp), contentAlignment = Alignment.Center) {
                            Pill("Load earlier messages", MousseIcons.chevronDown) { watcher?.earlier() }
                        }
                    }
                }
                if (current.viewingHistory) {
                    Box(Modifier.align(Alignment.BottomCenter).padding(bottom = 12.dp)) {
                        Pill("Back to latest", MousseIcons.arrowDown, raised = true) { watcher?.latest() }
                    }
                }
            }
        }
        ReadAloudBar(voice)
        if (current?.loaded == true) {
            ThreadComposer(composer, current.working, controls, current.runId, computer = computer,
                newThread = newThread, settingsSaving = settings?.saving == true, draft = draft,
                reply = replying, onReplyDone = { replying = null })
        } else {
            Spacer(Modifier.padding(listPadding()))
        }
    }
    if (settingsOpen && settings != null && current != null) {
        ThreadSettingsSheet(settings, current, enabled = true) { settingsOpen = false }
    }
}

/** What the transcript shows, newest first: single messages, and runs of steps folded together. */
internal sealed interface Entry {
    val key: String

    data class Message(val row: MobileMessage, val older: String?, val newer: String?) : Entry {
        override val key get() = row.id
    }

    data class Steps(val rows: List<MobileMessage>) : Entry {
        override val key get() = "steps-" + rows.first().id
    }
}

private fun transcriptEntries(messages: List<MobileMessage>, outgoing: List<uniffi.mousse_mobile_core.MobileOutgoing>): List<Entry> {
    val held = heldHostRows(messages.map { it.sendKeys }, outgoing).toHashSet()
    val rows = messages.filterIndexed { index, _ -> index.toUInt() !in held }
    val entries = mutableListOf<Entry>()
    var steps = mutableListOf<MobileMessage>()
    fun flush() {
        if (steps.isNotEmpty()) entries += Entry.Steps(steps)
        steps = mutableListOf()
    }
    rows.forEachIndexed { index, row ->
        if (row.hidden) return@forEachIndexed
        // A turn's outcome (stopped, interrupted, failed) is a message of its own, never folded into the steps.
        if (row.step != null && row.outcome == null) {
            steps += row
        } else {
            flush()
            entries += Entry.Message(row, rows.getOrNull(index - 1)?.id, rows.getOrNull(index + 1)?.id)
        }
    }
    flush()
    return entries.asReversed()
}

/** A message the person typed: not a notice from Mousse, nor one an agent or a bot sent. */
private fun ownMessage(row: MobileMessage) = row.role == "user" && row.notice == null && row.sender == null

/** A message the actions work on: the person's, an agent's or the reply, with words; not a notice or a turn's end. */
private fun actionable(row: MobileMessage) =
    row.notice == null && row.outcome == null && row.step == null && (row.role == "user" || row.role == "assistant") && row.text.isNotEmpty()

/** Whose message a reply answers, in the bar over the composer. */
private fun replyTitle(row: MobileMessage) = when {
    row.sender != null -> "Replying to ${row.sender!!.name}"
    row.role == "user" -> "Replying to your message"
    else -> "Replying to the agent"
}

@Composable
private fun MessageRow(
    row: MobileMessage,
    text: String,
    streaming: Boolean = false,
    grouped: Boolean = false,
    pickingText: Boolean = false,
    onQuote: (String) -> Unit = {},
    jump: (String) -> Unit = {},
    details: @Composable () -> Unit,
) {
    val c = Mousse.colors
    // A notice from Mousse, or a message another agent or a bot sent, is never drawn as the person's own (ThreadNotices.kt).
    row.notice?.let { NoticeRow(it); return }
    when (row.role) {
        "user" -> Column(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4).padding(top = messageGap(grouped), bottom = 2.dp),
            horizontalAlignment = Alignment.End) {
            if (row.steered) SteerLabel()
            if (text.isNotEmpty() || row.sender != null) {
                // A reply's quote (a `>` paragraph, as desktop writes it) shows as a quote that goes to its message.
                val parts = remember(text) { sentQuotes(text) }
                Box(Modifier.widthIn(max = 520.dp).fillMaxWidth(0.86f).wrapEnd()) {
                    SentBubble(row.sender) {
                        Picking(pickingText, onQuote) {
                            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                for (part in parts) {
                                    if (part.quote) ReplyQuote(null, part.text, onClick = { jump(part.text) })
                                    else Text(part.text, style = Mousse.type.body, color = c.text)
                                }
                            }
                        }
                    }
                }
            }
            Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(6.dp),
                modifier = Modifier.padding(top = if (text.isNotEmpty()) 6.dp else 0.dp)) { details() }
        }
        "assistant" -> Column(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp)) {
            if (text.isNotEmpty()) Picking(pickingText, onQuote) { Markdown(text, streaming = streaming) }
            details()
        }
        else -> if (row.outcome != null) OutcomeRow(row, text, details) else Column(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4, vertical = 6.dp)) {
            Row(Modifier.fillMaxWidth().clip(MousseShapes.control).background(c.warning.fade(0.10f)).padding(12.dp)) {
                Icon(MousseIcons.info, c.warning, size = 16.dp, modifier = Modifier.padding(top = 2.dp))
                Spacer(Modifier.width(10.dp))
                SelectionContainer { Text(text, style = Mousse.type.callout, color = c.text) }
            }
            Column(Modifier.padding(top = 6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) { details() }
        }
    }
}

/** A message's words, open for picking with the system's handles while [picking]; plain words otherwise. */
@Composable
internal fun Picking(picking: Boolean, onQuote: (String) -> Unit, content: @Composable () -> Unit) {
    if (picking) SelectableText(onQuote) { content() } else content()
}

/**
 * How a turn ended early, in desktop's words: its title (Stopped, Interrupted, Provider error…) and what it says. A
 * failure is tinted as an error; a stop or an interruption stays quiet.
 */
@Composable
private fun OutcomeRow(row: MobileMessage, text: String, details: @Composable () -> Unit) {
    val c = Mousse.colors
    val failed = row.outcome == MobileTurnEnd.FAILED
    val ink = if (failed) c.danger else c.textSecondary
    Column(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4, vertical = 6.dp)) {
        Row(
            Modifier.fillMaxWidth().clip(MousseShapes.control).background(if (failed) c.danger.fade(0.10f) else c.pressed)
                .padding(horizontal = 12.dp, vertical = 10.dp),
        ) {
            Icon(if (failed) MousseIcons.alert else MousseIcons.stop, ink, size = 16.dp, modifier = Modifier.padding(top = 2.dp))
            Spacer(Modifier.width(10.dp))
            Column {
                Text(row.step.orEmpty(), style = Mousse.type.subhead, color = if (failed) c.danger else c.text)
                if (text.isNotEmpty()) SelectionContainer { Text(text, style = Mousse.type.callout, color = c.textSecondary) }
            }
        }
        Column(Modifier.padding(top = 2.dp)) { details() }
    }
}

/** Desktop's step rows: one muted line each, folded into a count when there are many. */
@Composable
private fun StepGroup(entry: Entry.Steps, open: Set<String>, live: Boolean, toggle: (String) -> Unit) {
    val c = Mousse.colors
    val folded = entry.rows.size > 3 && entry.key !in open
    Column(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4, vertical = 4.dp)) {
        if (entry.rows.size > 3) {
            Row(
                Modifier.fillMaxWidth().heightIn(min = 40.dp).clip(MousseShapes.small)
                    .clickable(role = Role.Button, onClickLabel = if (folded) "Show steps" else "Hide steps") { toggle(entry.key) },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("${entry.rows.size} steps", style = Mousse.type.callout, color = c.textMuted)
                Spacer(Modifier.width(4.dp))
                Icon(MousseIcons.chevronRight, c.textMuted, size = 14.dp, modifier = Modifier.rotate(if (folded) 0f else 90f))
                Spacer(Modifier.width(10.dp))
                Box(Modifier.weight(1f).height(1.dp).background(c.line))
            }
        }
        val shown = if (folded) (if (live) listOf(entry.rows.last()) else emptyList()) else entry.rows
        for (row in shown) StepRow(row, row.id in open, active = live && row === entry.rows.last()) { toggle(row.id) }
    }
}

@Composable
private fun StepRow(row: MobileMessage, open: Boolean, active: Boolean, toggle: () -> Unit) {
    val c = Mousse.colors
    val step = row.step.orEmpty()
    val icon = when (step) {
        "Thinking" -> MousseIcons.sparkle
        "Warning" -> MousseIcons.alert
        "Progress", "Loaded skill" -> MousseIcons.info
        else -> MousseIcons.terminal
    }
    val hasText = row.text.isNotBlank()
    Column {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 36.dp).clip(MousseShapes.small)
                .then(if (hasText) Modifier.clickable(role = Role.Button, onClickLabel = if (open) "Hide details" else "Show details", onClick = toggle) else Modifier),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(icon, if (step == "Warning") c.warning else c.textMuted.fade(if (active) 1f else 0.8f), size = 16.dp)
            Spacer(Modifier.width(10.dp))
            Text(step, style = Mousse.type.callout, color = c.textMuted, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
            if (hasText) {
                Spacer(Modifier.width(4.dp))
                Icon(MousseIcons.chevronRight, c.textMuted.fade(0.7f), size = 13.dp, modifier = Modifier.rotate(if (open) 90f else 0f))
            }
        }
        if (open && hasText) {
            SelectionContainer {
                if (step == "Thinking") {
                    Text(row.text, style = Mousse.type.callout, color = c.textMuted, modifier = Modifier.padding(start = 26.dp, bottom = 8.dp))
                } else {
                    Text(row.text, style = Mousse.type.codeSmall, color = c.text,
                        modifier = Modifier.padding(start = 26.dp, bottom = 8.dp).fillMaxWidth().clip(MousseShapes.code).background(c.sunken).padding(10.dp))
                }
            }
        }
    }
}

@Composable
private fun WorkingRow() {
    Row(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        WorkingDots()
        Spacer(Modifier.width(10.dp))
        ShimmerText("Working…", Mousse.type.callout, Mousse.colors.textSecondary)
    }
}

@Composable
internal fun Pill(text: String, icon: MousseIcon, raised: Boolean = false, onClick: () -> Unit) {
    val c = Mousse.colors
    Row(
        Modifier.heightIn(min = 40.dp)
            .then(if (raised) Modifier.lit(MousseShapes.pill, c.elevated, LitKind.Pill) else Modifier.background(c.pressed, MousseShapes.pill))
            .clip(MousseShapes.pill)
            .clickable(role = Role.Button, onClick = onClick).padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, c.textSecondary, size = 15.dp)
        Spacer(Modifier.width(6.dp))
        Text(text, style = Mousse.type.subhead, color = c.text)
    }
}

@Composable
private fun TranscriptSkeleton() {
    val shade = Mousse.colors.skeleton
    Column(Modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(14.dp, Alignment.Bottom)) {
        Box(Modifier.align(Alignment.End).size(width = 210.dp, height = 44.dp).clip(MousseShapes.bubble).background(shade))
        repeat(3) { index ->
            Box(Modifier.fillMaxWidth(if (index == 2) 0.55f else 0.92f).height(14.dp).clip(MousseShapes.pill).background(shade))
        }
        Box(Modifier.align(Alignment.End).size(width = 150.dp, height = 44.dp).clip(MousseShapes.bubble).background(shade))
    }
}
