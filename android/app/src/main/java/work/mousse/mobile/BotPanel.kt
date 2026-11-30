package work.mousse.mobile

import android.graphics.Bitmap
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Locale
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.MobileActionFailure
import uniffi.mousse_mobile_core.MobileBotDetails
import uniffi.mousse_mobile_core.MobileBotLive
import uniffi.mousse_mobile_core.MobileBotPanel
import uniffi.mousse_mobile_core.MobileBotRow
import uniffi.mousse_mobile_core.MobileBrowserState
import uniffi.mousse_mobile_core.MobileChildThreads
import uniffi.mousse_mobile_core.MobileWorkTone

/** The panel's sections, most useful first (docs/phone-bot-panel.md). */
internal enum class BotPanelSection(val title: String) { Now("Now"), Browser("Browser"), Limits("Limits"), Settings("Settings"), About("About") }

/**
 * A bot's panel: what it does now, its browser, its limits, its settings and about it. Opened from the chat's top bar
 * or by swiping left on the chat; a row of Now opens its thread over the chat.
 */
@Composable
internal fun BotPanel(
    computer: String,
    bot: MobileBotRow,
    picture: Bitmap?,
    happy: Boolean,
    live: MobileBotLive?,
    activity: String?,
    panel: MobileBotPanel,
    section: BotPanelSection,
    onSection: (BotPanelSection) -> Unit,
    browser: BrowserShown?,
    close: () -> Unit,
    keepWatching: () -> Unit,
) {
    val c = Mousse.colors
    var details by remember(computer, bot.id) { mutableStateOf<MobileBotDetails?>(null) }
    var reload by remember { mutableStateOf(0) }
    LaunchedEffect(panel, reload) { details = panel.details() }
    Column(Modifier.fillMaxSize().background(c.canvas)) {
        DetailBar(
            bot.name, close,
            leading = { BotFace(bot, picture, MousseTokens.faceHeader, happy = happy) },
            subtitle = (live?.line ?: bot.status)?.let { line -> { Text(line, style = Mousse.type.caption, color = c.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis) } },
        )
        SectionTabs(BotPanelSection.entries.map { it.title }, section.ordinal, { onSection(BotPanelSection.entries[it]) },
            Modifier.padding(vertical = 6.dp))
        LazyColumn(Modifier.fillMaxSize(), contentPadding = listPadding()) {
            when (section) {
                BotPanelSection.Now -> nowSection(computer, bot, live, activity, panel)
                BotPanelSection.Browser -> browserSection(bot, live, browser, keepWatching)
                BotPanelSection.Limits -> limitsSection(live, details)
                BotPanelSection.Settings -> settingsSection(bot, details, panel) { reload++ }
                BotPanelSection.About -> aboutSection(bot, picture, live, details)
            }
        }
    }
}

/** One group of rows under a quiet label, on one lit surface. */
private fun LazyListScope.group(label: String?, key: String, content: @Composable ColumnScope.() -> Unit) {
    item(key = key) {
        Column(Modifier.padding(horizontal = MousseTokens.space4)) {
            if (label != null) {
                Text(label, style = Mousse.type.caption, color = Mousse.colors.textSecondary,
                    modifier = Modifier.padding(start = 4.dp, top = MousseTokens.space4, bottom = 6.dp))
            } else {
                Spacer(Modifier.height(MousseTokens.space3))
            }
            GroupCard(content = content)
        }
    }
}

private fun LazyListScope.note(text: String, key: String) {
    item(key = key) {
        Text(text, style = Mousse.type.footnote, color = Mousse.colors.textMuted,
            modifier = Modifier.padding(horizontal = MousseTokens.space4 + 4.dp, vertical = MousseTokens.space2))
    }
}

@Composable
internal fun MobileWorkTone.color(): Color = when (this) {
    MobileWorkTone.WORKING -> Mousse.colors.running
    MobileWorkTone.WAITING -> Mousse.colors.needsYou
    MobileWorkTone.IDLE -> Mousse.colors.textMuted
    MobileWorkTone.DONE -> Mousse.colors.success
    MobileWorkTone.FAILED -> Mousse.colors.danger
}

internal val MobileWorkTone.tone: Tone get() = when (this) {
    MobileWorkTone.WORKING -> Tone.Running
    MobileWorkTone.WAITING -> Tone.NeedsYou
    MobileWorkTone.IDLE -> Tone.Neutral
    MobileWorkTone.DONE -> Tone.Success
    MobileWorkTone.FAILED -> Tone.Danger
}

/** A quiet line of facts under a row's title: "Working · mousse-mobile · 12m". */
@Composable
private fun Facts(vararg parts: String?, tone: Color? = null) {
    val words = parts.filterNotNull().filter { it.isNotBlank() }
    if (words.isEmpty()) return
    Text(words.joinToString(" · "), style = Mousse.type.caption, color = tone ?: Mousse.colors.textSecondary,
        maxLines = 2, overflow = TextOverflow.Ellipsis)
}

@Composable
private fun InfoRow(title: String, value: String? = null, detail: String? = null, valueTone: Color? = null) {
    val c = Mousse.colors
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = MousseTokens.space4, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, style = Mousse.type.rowTitle, color = c.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (detail != null) {
                Spacer(Modifier.height(2.dp))
                Text(detail, style = Mousse.type.caption, color = c.textSecondary, maxLines = 3, overflow = TextOverflow.Ellipsis)
            }
        }
        if (value != null) {
            Spacer(Modifier.width(MousseTokens.space3))
            Text(value, style = Mousse.type.footnote, color = valueTone ?: c.textSecondary, textAlign = TextAlign.End)
        }
    }
}

// ------------------------------------------------------------------ Now

private fun LazyListScope.nowSection(computer: String, bot: MobileBotRow, live: MobileBotLive?, activity: String?, panel: MobileBotPanel) {
    item(key = "status") { NowStatus(bot, live, activity) }
    if (live == null) {
        item(key = "loading") { SkeletonRows(3) }
        return
    }
    if (live.work.isNotEmpty()) {
        group("Working on", "work") {
            live.work.forEachIndexed { index, work ->
                if (index > 0) Hairline(inset = MousseTokens.space4)
                WorkRow(work, panel)
            }
        }
    }
    val going = live.threads.filter { it.going }
    val recent = live.threads.filter { !it.going }
    if (going.isNotEmpty()) group("Threads it started", "going") { ThreadTree(computer, going, panel) }
    if (recent.isNotEmpty()) group(if (going.isEmpty()) "Threads it started" else "Recent", "recent") { ThreadTree(computer, recent, panel) }
    if (live.tasks.isNotEmpty()) {
        group("Checklist", "tasks") {
            live.tasks.forEach { task ->
                Row(Modifier.fillMaxWidth().heightIn(min = 44.dp).padding(horizontal = MousseTokens.space4, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(18.dp).clip(CircleShape).background(if (task.done) Mousse.colors.success.fade(0.18f) else Color.Transparent)
                        .border(1.5.dp, if (task.done) Color.Transparent else Mousse.colors.lineStrong, CircleShape),
                        contentAlignment = Alignment.Center) {
                        if (task.done) Icon(MousseIcons.check, Mousse.colors.success, size = 12.dp)
                        else if (task.active) Box(Modifier.size(6.dp).clip(CircleShape).background(Mousse.colors.running))
                    }
                    Spacer(Modifier.width(10.dp))
                    Column(Modifier.weight(1f)) {
                        Text(task.text, style = Mousse.type.subhead, color = if (task.done) Mousse.colors.textSecondary else Mousse.colors.text)
                        task.note?.let { Facts(it) }
                    }
                }
            }
        }
    }
    if (live.watchers.isNotEmpty()) {
        group("Background", "watchers") {
            live.watchers.forEachIndexed { index, watcher ->
                if (index > 0) Hairline(inset = MousseTokens.space4)
                InfoRow(watcher.title, relativeAge(watcher.startedAt), watcher.lastLine)
            }
        }
    }
    if (live.work.isEmpty() && live.threads.isEmpty() && live.tasks.isEmpty() && live.watchers.isEmpty()) {
        note("Nothing is going on now.", "idle")
    }
}

@Composable
private fun NowStatus(bot: MobileBotRow, live: MobileBotLive?, activity: String?) {
    val c = Mousse.colors
    Column(Modifier.padding(horizontal = MousseTokens.space4, vertical = MousseTokens.space2)) {
        val line = activity ?: live?.line ?: bot.status
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (bot.state == "working" || activity != null) {
                WorkingDots(c.accentText)
                Spacer(Modifier.width(8.dp))
            }
            Text(line ?: "Idle", style = Mousse.type.callout, color = c.text, maxLines = 3, overflow = TextOverflow.Ellipsis)
        }
        live?.let { now ->
            val warnings = listOfNotNull(
                "Waiting on you in the chat".takeIf { now.needsYou },
                now.held?.let { "$it. Continue or stop on your computer." },
                now.error,
            )
            warnings.forEach { warning ->
                Spacer(Modifier.height(8.dp))
                Row(Modifier.fillMaxWidth().clip(MousseShapes.control).background(c.needsYou.fade(0.12f))
                    .padding(horizontal = 12.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(MousseIcons.alert, c.needsYou, size = 16.dp)
                    Spacer(Modifier.width(8.dp))
                    Text(warning, style = Mousse.type.footnote, color = c.text)
                }
            }
        }
    }
}

@Composable
private fun WorkRow(work: uniffi.mousse_mobile_core.MobileBotWork, panel: MobileBotPanel) {
    val scope = rememberCoroutineScope()
    var failure by remember(work.id) { mutableStateOf<MobileActionFailure?>(null) }
    var stopping by remember(work.id) { mutableStateOf(false) }
    TreeRow(
        work.title, 0,
        dot = work.tone.color(),
        detail = {
            Column {
                Facts(work.label, work.model, if (work.scheduled) "Scheduled" else null, relativeAge(work.startedAt))
                work.detail?.let { Facts(it) }
                failure?.let { Facts(it.reason, tone = Mousse.colors.danger) }
            }
        },
        trailing = {
            if (stopping) Box(Modifier.size(MousseTokens.touch), contentAlignment = Alignment.Center) { Spinner(16.dp) }
            else IconButton(MousseIcons.stop, "Stop ${work.title}", {
                stopping = true
                scope.launch {
                    failure = panel.stopWork(work.id)
                    stopping = false
                }
            })
        },
    )
    work.subagents.forEach { agent ->
        TreeRow(agent.title, 1, dot = Mousse.colors.running.fade(0.6f), detail = { Facts("Subagent", agent.model) })
    }
}

/** Threads with their children: each row opens its thread; its arrow loads what it started, as deep as it goes. */
@Composable
private fun ThreadTree(computer: String, threads: List<uniffi.mousse_mobile_core.MobileBotThread>, panel: MobileBotPanel) {
    val open = LocalOpenThread.current
    val expanded = remember { mutableStateMapOf<String, MobileChildThreads?>() }
    val scope = rememberCoroutineScope()
    fun toggle(id: String) {
        if (expanded.containsKey(id)) expanded.remove(id)
        else {
            expanded[id] = null
            scope.launch { expanded[id] = panel.children(id) }
        }
    }
    @Composable
    fun children(id: String, depth: Int) {
        if (!expanded.containsKey(id)) return
        val loaded = expanded[id]
        when {
            loaded == null -> Box(Modifier.fillMaxWidth().height(44.dp), contentAlignment = Alignment.Center) { Spinner(14.dp) }
            loaded.failure != null -> TreeRow(loaded.failure!!.reason, depth, detail = null, dot = Mousse.colors.danger)
            loaded.threads.isEmpty() -> TreeRow("Started nothing", depth, dot = null)
            else -> loaded.threads.forEach { child ->
                TreeRow(
                    child.title, depth,
                    dot = child.tone.color(),
                    detail = { Facts(child.label, child.model, child.computer, relativeAge(child.updatedAt)) },
                    expanded = expanded.containsKey(child.id), onExpand = { toggle(child.id) },
                    onClick = open?.let { { it(ThreadToOpen(computer, child.id, child.title)) } },
                    trailing = { Chevron() },
                )
                children(child.id, depth + 1)
            }
        }
    }
    threads.forEachIndexed { index, thread ->
        if (index > 0) Hairline(inset = MousseTokens.space4)
        TreeRow(
            thread.title, 0,
            dot = thread.tone.color(),
            detail = { Facts(thread.label, thread.project, relativeAge(thread.updatedAt)) },
            expanded = expanded.containsKey(thread.id), onExpand = { toggle(thread.id) },
            onClick = open?.let { { it(ThreadToOpen(computer, thread.id, thread.title)) } },
            trailing = { Chevron() },
        )
        children(thread.id, 1)
    }
}

// ------------------------------------------------------------------ Browser

private fun LazyListScope.browserSection(bot: MobileBotRow, live: MobileBotLive?, shown: BrowserShown?, keepWatching: () -> Unit) {
    val view = shown?.view
    val failure = view?.failure
    item(key = "browser") {
        val c = Mousse.colors
        Column(Modifier.padding(horizontal = MousseTokens.space4, vertical = MousseTokens.space2)) {
            when {
                failure != null && view.frame == null -> StateView(failure.icon, failure.label, view.reason ?: failure.browserLine, tone = failure.tone)
                view == null || (view.state == MobileBrowserState.STARTING && shown.picture == null) ->
                    Box(Modifier.fillMaxWidth().height(200.dp), contentAlignment = Alignment.Center) { Spinner(22.dp, c.accent) }
                view.state == MobileBrowserState.WINDOWED -> StateView(MousseIcons.computer, "Open in a window on your computer", "Nothing is pictured while it is.")
                view.state == MobileBrowserState.CLOSED && shown.picture == null ->
                    StateView(MousseIcons.computer, "The browser is closed", "${bot.name}'s browser opens when it browses.")
                else -> {
                    Text(view.title ?: "Browser", style = Mousse.type.headline, color = c.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    view.url?.let { Text(it, style = Mousse.type.caption, color = c.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                    Spacer(Modifier.height(10.dp))
                    shown.picture?.let { ZoomableFrame(it, "${bot.name}'s browser: ${view.title ?: "page"}") }
                    Spacer(Modifier.height(8.dp))
                    val state = when {
                        view.state == MobileBrowserState.CLOSED -> "Closed · last picture"
                        view.stalled != null -> view.stalled
                        view.personHolds -> "You're using it on your computer"
                        view.loading -> "Loading…"
                        else -> "Live · view only"
                    }
                    Facts(state, if (view.tabs > 1u) "${view.tabs} tabs" else null)
                    listOfNotNull(view.needsYou, view.problem).forEach { line ->
                        Spacer(Modifier.height(8.dp))
                        Row(Modifier.fillMaxWidth().clip(MousseShapes.control).background(c.needsYou.fade(0.12f)).padding(12.dp)) {
                            Icon(MousseIcons.alert, c.needsYou, size = 16.dp)
                            Spacer(Modifier.width(8.dp))
                            Text(line, style = Mousse.type.footnote, color = c.text)
                        }
                    }
                    Spacer(Modifier.height(12.dp))
                    MousseButton("Keep watching over the chat", keepWatching, Modifier.fillMaxWidth())
                }
            }
        }
    }
    if (live?.browsing == true) note("${bot.name} is using the browser now.", "browsing")
    note("Pinch to zoom. Clicking and typing in it is on your computer.", "browser-note")
}

private val uniffi.mousse_mobile_core.CallFailureKind.browserLine: String
    get() = when (this) {
        uniffi.mousse_mobile_core.CallFailureKind.UPDATE_NEEDED -> "The live view needs a newer Mousse on your computer."
        else -> "Try again in a moment."
    }

// ------------------------------------------------------------------ Limits

private fun LazyListScope.limitsSection(live: MobileBotLive?, details: MobileBotDetails?) {
    val usage = live?.usage
    group(usage?.provider?.let { "Usage left · ${providerName(it)}" } ?: "Usage left", "usage") {
        when {
            usage == null -> InfoRow("Usage", "On your computer", "This computer doesn't send usage to phones yet.")
            usage.state == "reading" -> InfoRow("Reading usage…")
            usage.state == "no_info" -> InfoRow("No usage to show", detail = "The provider doesn't report it.")
            usage.state == "read_failed" -> InfoRow("Couldn't read usage", detail = "On the computer, the last read failed.")
            usage.state == "no_model" -> InfoRow("No model", detail = "It talks on no model offered there now.")
            usage.bars.isEmpty() && usage.budgetLeft == null -> InfoRow("No usage to show")
            else -> {
                usage.bars.forEachIndexed { index, bar ->
                    if (index > 0) Hairline(inset = MousseTokens.space4)
                    UsageBar(bar.label, bar.left.toInt(), detail = bar.resetsAt?.let { "Resets ${whenText(it)}" })
                }
                usage.budgetLeft?.let {
                    if (usage.bars.isNotEmpty()) Hairline(inset = MousseTokens.space4)
                    UsageBar("Spend budget", it.toInt())
                }
            }
        }
    }
    val used = details?.contextUsed
    val window = details?.contextWindow
    if (used != null && window != null) {
        group("Chat context", "context") {
            val share = ((used.toDouble() / window.toDouble()) * 100).toInt().coerceIn(0, 100)
            UsageBar("Context used", share, detail = "${compact(used)} of ${compact(window)} tokens", leftLabel = "used", rising = true)
        }
    }
    val today = details?.imagesToday
    val perDay = details?.imagesPerDay
    if (today != null && perDay != null && perDay > 0u) {
        group("Pictures", "images") {
            val share = (today.toDouble() / perDay.toDouble() * 100).toInt()
            UsageBar("Made today", share, detail = "$today of $perDay a day", leftLabel = "used", rising = true)
        }
    }
    details?.weekTurns?.let { turns ->
        group("Last 7 days", "week") {
            InfoRow("Chat turns", turns.toString())
            details.weekInputPerTurn?.let { Hairline(inset = MousseTokens.space4); InfoRow("Tokens in, per turn", compact(it)) }
            details.weekOutputPerTurn?.let { Hairline(inset = MousseTokens.space4); InfoRow("Tokens out, per turn", compact(it)) }
        }
    }
    if (details == null) item(key = "loading") { SkeletonRows(2) }
}

private fun providerName(id: String): String = when {
    id.contains("claude", true) || id.contains("anthropic", true) -> "Claude"
    id.contains("codex", true) || id.contains("openai", true) -> "OpenAI"
    id.contains("gemini", true) || id.contains("google", true) -> "Gemini"
    else -> id
}

private fun compact(n: ULong): String = when {
    n >= 1_000_000u -> String.format(Locale.US, "%.1fM", n.toDouble() / 1e6)
    n >= 1_000u -> "${(n.toDouble() / 1e3).toInt()}k"
    else -> n.toString()
}

/** A time ahead or behind as people say it: "13:00", "Tue 09:00", "3 Dec". */
internal fun whenText(iso: String, now: Long = System.currentTimeMillis()): String {
    val time = listOf("yyyy-MM-dd'T'HH:mm:ss.SSSX", "yyyy-MM-dd'T'HH:mm:ssX").firstNotNullOfOrNull { pattern ->
        runCatching { SimpleDateFormat(pattern, Locale.US).parse(iso)?.time }.getOrNull()
    } ?: return iso
    val at = Calendar.getInstance().apply { timeInMillis = time }
    val today = Calendar.getInstance().apply { timeInMillis = now }
    val days = ((time - now) / 86_400_000L)
    val pattern = when {
        at.get(Calendar.YEAR) == today.get(Calendar.YEAR) && at.get(Calendar.DAY_OF_YEAR) == today.get(Calendar.DAY_OF_YEAR) -> "HH:mm"
        days in -6..6 -> "EEE HH:mm"
        else -> "d MMM"
    }
    return SimpleDateFormat(pattern, Locale.getDefault()).format(java.util.Date(time))
}

// ------------------------------------------------------------------ Settings

private fun LazyListScope.settingsSection(bot: MobileBotRow, details: MobileBotDetails?, panel: MobileBotPanel, changed: () -> Unit) {
    if (details == null) {
        item(key = "loading") { SkeletonRows(4) }
        return
    }
    details.failure?.let { failure ->
        item(key = "failure") { StateView(failure.icon, failure.label, details.reason, tone = failure.tone) }
        return
    }
    group("Runs on", "models") {
        if (details.models.isEmpty()) {
            InfoRow("Models", if (details.full) "On your computer" else "Needs Full access",
                if (details.full) null else "Give this phone Full access to bots in Settings, Devices on your computer to see them here.")
        } else {
            details.models.forEachIndexed { index, row ->
                if (index > 0) Hairline(inset = MousseTokens.space4)
                InfoRow(row.level, row.model ?: "—", row.detail)
            }
        }
    }
    group("Can use", "permissions") {
        details.fullTrust?.let { trust ->
            InfoRow("Allow everything", if (trust) "On" else "Off", valueTone = if (trust) Mousse.colors.warning else null)
            if (details.permissions.isNotEmpty()) Hairline(inset = MousseTokens.space4)
        }
        if (details.permissions.isEmpty() && details.fullTrust == null) InfoRow("Nothing extra", detail = "Only what every bot may use.")
        details.permissions.forEachIndexed { index, permission ->
            if (index > 0) Hairline(inset = MousseTokens.space4)
            Box(Modifier.padding(start = if (permission.inset) MousseTokens.space4 else 0.dp)) {
                InfoRow(
                    permission.title,
                    permission.mark ?: when (permission.enabled) { true -> "On"; false -> "Off"; null -> null },
                    listOfNotNull(permission.note, "Asks first".takeIf { permission.asksFirst }).joinToString(" · ").ifBlank { null },
                    valueTone = if (permission.mark != null) Mousse.colors.warning else null,
                )
            }
        }
    }
    item(key = "pause") { PauseRow(bot, details.full, panel, changed) }
    note("Models, what it can use, schedules, memory and devices change on your computer.", "settings-note")
}

@Composable
private fun PauseRow(bot: MobileBotRow, full: Boolean, panel: MobileBotPanel, changed: () -> Unit) {
    val scope = rememberCoroutineScope()
    var sending by remember { mutableStateOf(false) }
    var failure by remember { mutableStateOf<MobileActionFailure?>(null) }
    val paused = bot.state == "paused"
    Column(Modifier.padding(horizontal = MousseTokens.space4, vertical = MousseTokens.space4)) {
        MousseButton(
            if (paused) "Resume ${bot.name}" else "Pause ${bot.name}",
            {
                sending = true
                scope.launch {
                    failure = panel.setPaused(!paused)
                    sending = false
                    if (failure == null) changed()
                }
            },
            Modifier.fillMaxWidth(), enabled = full && !sending,
        )
        Spacer(Modifier.height(6.dp))
        Text(
            failure?.reason ?: if (!full) "Pausing needs Full access for this phone on your computer."
            else if (paused) "Its schedules, wake-ups and background commands are stopped. Chat still works."
            else "Stops its schedules, wake-ups and background commands. Chat still works.",
            style = Mousse.type.footnote, color = if (failure != null) Mousse.colors.danger else Mousse.colors.textMuted,
            modifier = Modifier.padding(horizontal = 4.dp),
        )
    }
}

// ------------------------------------------------------------------ About

private fun LazyListScope.aboutSection(bot: MobileBotRow, picture: Bitmap?, live: MobileBotLive?, details: MobileBotDetails?) {
    item(key = "hero") {
        val c = Mousse.colors
        Column(Modifier.fillMaxWidth().padding(vertical = MousseTokens.space5), horizontalAlignment = Alignment.CenterHorizontally) {
            BotFace(bot, picture, MousseTokens.faceHero * 1.25f, label = bot.name)
            Spacer(Modifier.height(12.dp))
            Text(bot.name, style = Mousse.type.title, color = c.text)
            bot.description?.let {
                Spacer(Modifier.height(6.dp))
                Text(it, style = Mousse.type.callout, color = c.textSecondary, textAlign = TextAlign.Center,
                    modifier = Modifier.padding(horizontal = MousseTokens.space6))
            }
        }
    }
    val schedules = details?.schedules.orEmpty()
    val reminders = details?.reminders.orEmpty()
    if (schedules.isNotEmpty()) {
        group("Schedules", "schedules") {
            schedules.forEachIndexed { index, run ->
                if (index > 0) Hairline(inset = MousseTokens.space4)
                InfoRow(
                    run.name ?: run.label,
                    if (run.paused) "Paused" else run.nextAt?.let { whenText(it) },
                    listOfNotNull(run.label.takeIf { run.name != null }, run.does).joinToString(" · ").ifBlank { null },
                )
            }
        }
    }
    if (reminders.isNotEmpty()) {
        group("Reminders", "reminders") {
            reminders.forEachIndexed { index, reminder ->
                if (index > 0) Hairline(inset = MousseTokens.space4)
                InfoRow(reminder.text.ifBlank { "Wake up" }, reminder.dueAt?.let { whenText(it) }, reminder.wake?.let { "Or $it" })
            }
        }
    }
    group(null, "files") {
        InfoRow("Files", "On your computer", "The phone can't list a bot's files yet.")
        live?.createdAt?.let {
            Hairline(inset = MousseTokens.space4)
            InfoRow("Made", whenText(it))
        }
    }
    if (details == null) item(key = "loading") { SkeletonRows(2) }
}
