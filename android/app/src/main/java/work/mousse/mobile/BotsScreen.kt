package work.mousse.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberTopAppBarState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import android.os.SystemClock
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.MobileBotRow
import uniffi.mousse_mobile_core.MobileBotView
import uniffi.mousse_mobile_core.MobileBots
import uniffi.mousse_mobile_core.MobileComposer
import uniffi.mousse_mobile_core.plainBotTags
import uniffi.mousse_mobile_core.MobileSessions
import uniffi.mousse_mobile_core.MobileThreadLink
import uniffi.mousse_mobile_core.MobileBotMessage
import uniffi.mousse_mobile_core.quoteLine
import uniffi.mousse_mobile_core.threadLinks

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun BotsScreen(
    sessions: MobileSessions,
    computer: String,
    computerName: String,
    botId: String?,
    botName: String,
    back: () -> Unit,
    open: (MobileBotRow) -> Unit,
) {
    val core = LocalCoreObjects.current
    var state by remember(computer, botId) { mutableStateOf<MobileBotView?>(null) }
    var reader by remember(computer, botId) { mutableStateOf<MobileBots?>(null) }
    var fault by remember(computer, botId) { mutableStateOf(false) }
    LaunchedEffect(sessions, computer, botId) {
        try {
            val watcher = core.bots(sessions, computer, botId)
            reader = watcher
            try {
                var next = watcher.current()
                while (true) {
                    state = next
                    next = watcher.next(next.revision)
                }
            } finally {
                reader = null
                watcher.stop()
                watcher.destroy()
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            fault = true
        }
    }
    val view = state
    val happy = rememberHappyBots(view?.bots)
    if (botId == null) {
        val scroll = TopAppBarDefaults.exitUntilCollapsedScrollBehavior(rememberTopAppBarState())
        Screen(Modifier.nestedScroll(scroll.nestedScrollConnection)) {
            LargeTitleBar("Bots", scroll, onBack = back)
            LazyColumn(Modifier.fillMaxSize(), contentPadding = listPadding()) {
                when {
                    fault -> item { StateView(MousseIcons.alert, "Couldn’t load bots.", tone = Tone.Danger) }
                    view?.failure != null -> item {
                        val failure = view.failure!!
                        StateView(failure.icon, failure.label, view.reason?.takeIf { it != failure.label }, tone = failure.tone)
                    }
                    view?.loaded != true -> item { SkeletonRows(4) }
                    view.bots.isEmpty() -> item {
                        StateView(MousseIcons.mouse, "No bots", view.reason ?: "Bots you share with this phone on $computerName show up here.")
                    }
                    else -> cardItems(view.bots, key = { it.id }) { bot ->
                        val picture = rememberBotPicture(computer, bot, reader)
                        ListRow(
                            bot.name,
                            onClick = { open(bot) },
                            leading = { BotFace(bot, picture, MousseTokens.faceList, happy = bot.id in happy) },
                            detail = { BotDetail(bot) },
                            trailing = { Chevron() },
                        )
                    }
                }
            }
        }
        return
    }

    val profile = view?.bots?.firstOrNull { it.id == botId }
    // `@` tags the owner's other bots: the chat's own view holds only this bot, so the computer's list is read once the
    // first `@` is typed, and kept while the chat is open.
    val mentionFeed = remember(computer, botId) { BotMentionFeed() }
    if (mentionFeed.wanted) LaunchedEffect(sessions, computer, botId) {
        try {
            val list = core.bots(sessions, computer, null)
            try {
                var next = list.current()
                while (true) {
                    if (next.loaded || next.bots.isNotEmpty()) mentionFeed.rows = next.bots.filter { it.id != botId }
                    else if (next.failure != null) mentionFeed.rows = emptyList()
                    next = list.next(next.revision)
                }
            } finally {
                list.stop()
                list.destroy()
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            mentionFeed.rows = emptyList()
        }
    }
    val chatFace = profile?.let { rememberBotPicture(computer, it, reader) }
    val composer = remember(sessions, computer, botId) { core.botComposer(sessions, computer, botId) }
    val pictures = remember(sessions, computer, botId) { botMediaReader(core.botMedia(sessions, computer, botId), computer, botId) }
    val applets = remember(sessions, computer, botId) { core.botApplets(sessions, computer, botId) }
    val confirmed = remember(view?.messages) { view?.messages.orEmpty().flatMap { it.sendKeys } }
    val outgoing = rememberOutgoing(composer, confirmed)
    val transcript = rememberLazyListState()
    LaunchedEffect(view?.messages) {
        MarkdownCache.warm(view?.messages.orEmpty().asReversed().filter { !it.owner }.take(60).map { it.text })
    }
    LaunchedEffect(botId, view?.messages?.lastOrNull()?.id, view?.reply != null, outgoing.lastOrNull()?.id) {
        if (view?.loaded == true) transcript.scrollToItem(0)
    }
    val c = Mousse.colors
    val name = profile?.name ?: botName
    val selection = rememberMessageSelection(computer to botId)
    val voice = rememberReadAloud()
    var replying by remember(computer, botId) { mutableStateOf<ReplyDraft?>(null) }
    var flash by remember(computer, botId) { mutableStateOf<String?>(null) }
    val messages = view?.messages.orEmpty()
    val picked = messages.filter { it.id in selection.ids }.map { ActionMessage(it.id, it.text) }
    val reactions = rememberBotReactions(reader)
    ReactionRefusals(view?.reactionFailure, reactions)
    // A whole-message reply names the message it answers (desktop's `replyTo`), shown by its first line.
    fun replyTo(message: MobileBotMessage) = ReplyDraft(
        if (message.owner) "Replying to your message" else "Replying to ${name}’s message",
        quoteLine(message.text).ifEmpty { "Files" }, messageId = message.id,
    )
    val start = LocalBotPanelStart.current
    val panelState = rememberDetailPanelState(open = start != null && start != "mini")
    val scope = rememberCoroutineScope()
    val animated = !Mousse.reduceMotion
    var section by rememberSaveable(computer, botId) {
        mutableStateOf(BotPanelSection.entries.firstOrNull { it.name.equals(start, ignoreCase = true) } ?: BotPanelSection.Now)
    }
    var watching by rememberSaveable(computer, botId) { mutableStateOf(start == "mini") }
    val panel = remember(sessions, computer, botId) { core.botPanel(sessions, computer, botId) }
    val openPanel: () -> Unit = { scope.launch { panelState.open(animated) } }
    val launched = view?.live?.threads.orEmpty()
    val describe: (MobileThreadLink) -> LinkedThread? = { link ->
        launched.firstOrNull { it.id == link.thread && link.node == null }?.let { LinkedThread(it.title, it.label, it.tone.tone) }
    }
    ThreadLinkHost(sessions, computer, titleOf = { link -> describe(link)?.title }) {
    // One watch at a time: the panel's Browser at full rate, else the small window, and neither under an opened thread.
    val threadOver = LocalThreadOver.current
    val browserWatch = when {
        panelState.open && section == BotPanelSection.Browser && !threadOver -> BrowserWatch.Full
        watching && !panelState.visible && !threadOver -> BrowserWatch.Mini
        else -> null
    }
    val browser = rememberBotBrowser(sessions, computer, botId, browserWatch)
    DetailPanelHost(
        panelState,
        panel = {
            if (profile != null) {
                BotPanel(
                    computer, profile, chatFace, profile.id in happy, view?.live, view?.activity, panel, section, { section = it },
                    browser, close = { scope.launch { panelState.close(animated) } },
                    keepWatching = {
                        watching = true
                        scope.launch { panelState.close(animated) }
                    },
                )
            }
        },
    ) {
    DemoMessageActions(
        LocalMessageActionsStart.current,
        messages.filter { it.text.isNotEmpty() }.asReversed().map { ActionMessage(it.id, it.text) }, selection, voice,
        reactable = messages.lastOrNull { !it.owner && it.text.isNotEmpty() }?.let { ActionMessage(it.id, it.text) },
    ) { message, words ->
        messages.firstOrNull { it.id == message.id }?.let {
            replying = if (words != null) quoteReply(replyTo(it).title, words) else replyTo(it)
        }
    }

    Screen {
        if (selection.active || selection.textOf != null) MessageSelectionBar(
            selection, picked, voice,
            titleOf = { message -> quoteLine(message.text) },
            reply = { message -> messages.firstOrNull { it.id == message.id }?.let { replying = replyTo(it) } },
        ) else DetailBar(
            name, back,
            leading = profile?.let { { BotFace(it, chatFace, MousseTokens.faceHeader, happy = it.id in happy) } },
            subtitle = profile?.takeIf { it.state != null }?.let(::botLine)?.let { line ->
                { Text(line.text, style = Mousse.type.caption, color = line.tone.color(), maxLines = 1, overflow = TextOverflow.Ellipsis) }
            },
            actions = { if (profile != null) IconButton(MousseIcons.info, "About ${profile.name}", openPanel) },
            onTitleClick = profile?.let { { openPanel() } },
            titleClickLabel = "Open ${name}’s panel",
        )
        Box(Modifier.weight(1f).fillMaxWidth().detailPanelSwipe(panelState, scope, opens = true, animated = animated, enabled = profile != null)) {
            when {
                fault -> StateView(MousseIcons.alert, "Couldn’t load bots.", tone = Tone.Danger)
                view?.failure != null -> {
                    val failure = view.failure!!
                    StateView(failure.icon, failure.label, view.reason?.takeIf { it != failure.label }, tone = failure.tone)
                }
                view?.loaded != true -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { Spinner(22.dp, c.accent) }
                view.messages.isEmpty() && outgoing.isEmpty() && view.reply == null && view.activity == null && profile != null ->
                    BotHello(profile, chatFace)
            }
            if (view?.loaded == true && view.failure == null) {
                LazyColumn(Modifier.fillMaxSize(), state = transcript, reverseLayout = true, contentPadding = PaddingValues(vertical = 10.dp)) {
                    items(outgoing.asReversed(), key = { "out-" + it.id }) { OutgoingMessage(it, ownerTint = true) }
                    view.activity?.let { status -> item(key = "activity") { BotActivity(status) } }
                    view.reply?.let { reply ->
                        item(key = "reply") { BotReply(reply, null, streaming = true, grouped = view.messages.lastOrNull()?.owner == false) }
                    }
                    val newestFirst = view.messages.asReversed()
                    // A reply's quote goes to the message it answers, when that is loaded.
                    fun jump(id: String) {
                        val index = newestFirst.indexOfFirst { it.id == id }
                        if (index < 0) return
                        val above = outgoing.size + (if (view.activity != null) 1 else 0) + (if (view.reply != null) 1 else 0)
                        scope.launch {
                            transcript.animateScrollToItem(above + index)
                            flash = id
                            delay(1200)
                            flash = null
                        }
                    }
                    itemsIndexed(newestFirst, key = { _, message -> message.id }) { index, message ->
                        // Messages in a row from one side sit close together; a change of side gets room.
                        val grouped = newestFirst.getOrNull(index + 1)?.owner == message.owner
                        LaunchedEffect(message.id) {
                            if (message.sendKeys.isNotEmpty()) sendTrace("host row composed")
                        }
                        val card: @Composable () -> Unit = {
                            MessageCards(message.cards, pictures, message.id)
                            MessageApplets(message.applets, applets, message.id)
                            message.card?.let { card -> reader?.let { answers -> BotCard(card) { choice -> answers.answer(card.id, choice) } } }
                        }
                        // As on desktop, a reply shows what it answers unless that is the message right above it.
                        val quote: @Composable () -> Unit = {
                            message.replyTo?.takeIf { it.id != newestFirst.getOrNull(index + 1)?.id }?.let { quoted ->
                                ReplyQuote(
                                    if (quoted.owner) null else name,
                                    if (quoted.gone) "This message was removed." else quoted.text.ifEmpty { "Files" },
                                    onClick = if (quoted.gone) null else ({ jump(quoted.id) }),
                                )
                            }
                        }
                        val pickingText = selection.textOf == message.id
                        val onQuote: (String) -> Unit = { words ->
                            replying = quoteReply(replyTo(message).title, words)
                            selection.textOf = null
                        }
                        val actionable = message.text.isNotEmpty()
                        SwipeToReply(
                            enabled = view.canSend && !selection.active && selection.textOf == null,
                            onReply = { replying = replyTo(message) },
                            modifier = Modifier.selectableMessage(
                                selected = message.id in selection.ids || flash == message.id, selecting = selection.active,
                                onSelect = { selection.toggle(message.id) }, enabled = actionable && !pickingText,
                            ),
                        ) {
                        if (message.owner) {
                            Column(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4).padding(top = messageGap(grouped)),
                                horizontalAlignment = Alignment.End) {
                                Box(Modifier.widthIn(max = 520.dp).fillMaxWidth(0.86f).wrapEnd().padding(bottom = 4.dp)) { quote() }
                                if (message.text.isNotEmpty()) Box(Modifier.widthIn(max = 520.dp).fillMaxWidth(0.86f).wrapEnd()) {
                                    Picking(pickingText, onQuote) {
                                        Text(plainBotTags(message.text), style = Mousse.type.body, color = c.text,
                                            modifier = Modifier.clip(OwnerBubbleShape).background(c.ownerBubble).padding(horizontal = 14.dp, vertical = 10.dp))
                                    }
                                }
                                MessageMedia(message.media, pictures, message.id, Modifier.padding(top = 6.dp))
                                message.placeholder?.let { Placeholder(it) }
                                card()
                            }
                        } else {
                            Box {
                                BotReply(message.text, message.placeholder, grouped = grouped, quote = quote, pickingText = pickingText, onQuote = onQuote) {
                                    MessageMedia(message.media, pictures, message.id)
                                    card()
                                    val links = remember(message.text) { threadLinks(message.text) }
                                    ThreadLinkRows(links, describe)
                                    BotReactionChip(message, enabled = view.canReact && !selection.active) {
                                        scope.launch { reactions.react(message, null) }
                                    }
                                }
                                // One bot message selected: its quick reactions float just above it.
                                if (view.canReact && selection.ids.singleOrNull() == message.id) ReactionPopup(message.reaction) { emoji ->
                                    selection.clear()
                                    scope.launch { reactions.react(message, emoji) }
                                }
                            }
                        }
                        }
                    }
                }
            }
        }
        if (view?.loaded == true && !view.canSend) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(MousseIcons.refresh, c.warning, size = 16.dp)
                Spacer(Modifier.width(8.dp))
                Text("Update needed", style = Mousse.type.footnote, color = c.textSecondary)
            }
        }
        ReadAloudBar(voice)
        ThreadComposer(composer, working = false, enabled = view?.canSend == true && !fault,
            photoLimit = if (view?.canAttach == true) 10 else 0, placeholder = "Message $name",
            // As desktop's bot chat: `@` tags the owner's other bots on this computer.
            mentionBots = mentionFeed, reply = replying, onReplyDone = { replying = null })
    }
    if (watching && profile != null) {
        BrowserMiniPlayer(browser, profile.name,
            expand = {
                section = BotPanelSection.Browser
                openPanel()
            },
            close = { watching = false })
    }
    }
    }
}

/** Debug demo mode only: where a bot chat's panel starts (a section's name, or `mini` for the browser's small window). */
internal val LocalBotPanelStart = staticCompositionLocalOf<String?> { null }

@Composable
private fun BotDetail(bot: MobileBotRow) {
    Column {
        bot.description?.let {
            Text(it, style = Mousse.type.footnote, color = Mousse.colors.textSecondary, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        botLine(bot)?.let { line ->
            Spacer(Modifier.height(2.dp))
            Text(line.text, style = Mousse.type.caption, color = line.tone.color(), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

private class BotLine(val text: String, val tone: Tone)

/**
 * Desktop's line under a bot's name: what waits on the owner in amber, what it works on in the accent, otherwise Paused or
 * Idle. An older computer sends only the line, which is shown as it is.
 */
private fun botLine(bot: MobileBotRow): BotLine? = when (bot.state) {
    null -> bot.status?.let { BotLine(it, Tone.Neutral) }
    "paused" -> BotLine("Paused", Tone.Neutral)
    "needs_you", "stuck" -> BotLine(bot.status ?: "Needs you", Tone.Warning)
    "working" -> BotLine(bot.status ?: "Working…", Tone.Accent)
    else -> BotLine("Idle", Tone.Neutral)
}

/**
 * A bot's reply: the text without a bubble, across the chat's width. A chat with one bot shows its face once, in the
 * header, as one-to-one chats do; it isn't repeated beside each message.
 */
@Composable
private fun BotReply(
    text: String,
    placeholder: String?,
    streaming: Boolean = false,
    grouped: Boolean = false,
    quote: @Composable () -> Unit = {},
    pickingText: Boolean = false,
    onQuote: (String) -> Unit = {},
    extra: @Composable () -> Unit = {},
) {
    Column(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4).padding(top = messageGap(grouped)),
        verticalArrangement = Arrangement.spacedBy(6.dp)) {
        quote()
        if (text.isNotEmpty()) Picking(pickingText, onQuote) { Markdown(text, streaming = streaming) }
        placeholder?.let { Placeholder(it) }
        extra()
    }
}

/**
 * Desktop's "done" moment: a bot that was working and is now idle after a good run looks happy for 2.5 s
 * (botsStore.ts celebrate, BOT_HAPPY_MS).
 */
@Composable
private fun rememberHappyBots(bots: List<MobileBotRow>?): Set<String> {
    var happy by remember { mutableStateOf(emptyMap<String, Long>()) }
    val before = remember { mutableMapOf<String, String?>() }
    LaunchedEffect(bots) {
        val now = bots ?: return@LaunchedEffect
        val cheered = now.filter { before[it.id] == "working" && it.state == "idle" && it.lastOutcome == "ok" }
        now.forEach { before[it.id] = it.state }
        if (cheered.isNotEmpty()) happy = happy + cheered.associate { it.id to SystemClock.uptimeMillis() + 2500 }
    }
    LaunchedEffect(happy) {
        if (happy.isEmpty()) return@LaunchedEffect
        delay((happy.values.min() - SystemClock.uptimeMillis()).coerceAtLeast(0))
        happy = happy.filterValues { it > SystemClock.uptimeMillis() }
    }
    return happy.keys
}

@Composable
private fun Placeholder(text: String) {
    Text(text, style = Mousse.type.footnote, color = Mousse.colors.textSecondary,
        modifier = Modifier.clip(MousseShapes.control).background(Mousse.colors.sunken).padding(horizontal = 12.dp, vertical = 8.dp))
}

@Composable
private fun BotActivity(status: String) {
    Row(Modifier.padding(start = MousseTokens.space4, top = 10.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically) {
        WorkingDots(Mousse.colors.accentText)
        Spacer(Modifier.width(8.dp))
        ShimmerText(status, Mousse.type.footnote, Mousse.colors.textSecondary)
    }
}

/** An empty chat: the bot's whole face, its name and what it is for. */
@Composable
private fun BotHello(bot: MobileBotRow, picture: android.graphics.Bitmap?) {
    Column(Modifier.fillMaxSize().padding(32.dp), horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center) {
        BotFace(bot, picture, MousseTokens.faceHero, label = bot.name)
        Spacer(Modifier.height(16.dp))
        Text(bot.name, style = Mousse.type.title, color = Mousse.colors.text, textAlign = TextAlign.Center)
        bot.description?.let {
            Spacer(Modifier.height(6.dp))
            Text(it, style = Mousse.type.callout, color = Mousse.colors.textSecondary, textAlign = TextAlign.Center)
        }
    }
}
