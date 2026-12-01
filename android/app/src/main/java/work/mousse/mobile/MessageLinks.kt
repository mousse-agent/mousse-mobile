package work.mousse.mobile

import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.foundation.text.selection.DisableSelection
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.unit.em
import uniffi.mousse_mobile_core.parseMousseLink
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import android.os.SystemClock
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.ComputerStatusKind
import uniffi.mousse_mobile_core.MobileHomeView
import uniffi.mousse_mobile_core.MobileLink
import uniffi.mousse_mobile_core.MobileLinkKind
import uniffi.mousse_mobile_core.MobileThreadLinks
import uniffi.mousse_mobile_core.MobileThreadPeek
import uniffi.mousse_mobile_core.MobileThreadReach

/**
 * A `mousse://` link that reached the app from outside (a browser, notes, another chat), held until the home is up and
 * its computers are connecting, then opened there. Only a thread or bot link waits here; a pairing link goes straight
 * to pairing (MainActivity). The newest link wins, and one the home doesn't take within a minute (it came before this
 * phone was paired) is dropped rather than opened at a surprising time.
 */
internal object LinkInbox {
    private const val WAITS_MS = 60_000L
    private var postedAt = 0L
    var pending by mutableStateOf<MobileLink?>(null)
        private set

    fun post(link: MobileLink) {
        postedAt = SystemClock.elapsedRealtime()
        pending = link
    }

    fun take(): MobileLink? =
        pending.also { pending = null }?.takeIf { SystemClock.elapsedRealtime() - postedAt < WAITS_MS }
}

/** Opens links and says how their places stand, for the whole home. Absent outside it (the component gallery). */
internal val LocalLinkOpener = staticCompositionLocalOf<LinkOpener?> { null }

/** The computer whose text is on screen: a plain `mousse://thread/<id>` in it names a thread there. */
internal val LocalLinkSource = staticCompositionLocalOf<String?> { null }

/** Why a link doesn't open on the phone, with its address to copy. */
internal data class LinkNotice(val title: String, val text: String, val href: String)

/**
 * Where links go. A thread link opens the thread over the screen it was tapped on (Back comes back): a thread the home
 * lists opens at once; any other (hidden, a subagent, on another of the person's computers) is asked for by id on the
 * computers this phone is paired with, and opens on the one that has it. A bot link opens that bot's chat, a pairing
 * link pairing. Whatever can't open on the phone says why in a short sheet, never nothing. Following a link never does
 * more than navigate. A thread that takes a while to look up opens only if the person hasn't moved since they tapped
 * it (any screen opened or closed, [moved]), as on iOS.
 */
internal class LinkOpener(
    private val links: MobileThreadLinks,
    private val scope: CoroutineScope,
    private val view: () -> MobileHomeView,
    private val openAbove: (Above) -> Unit,
    private val pairWith: (String) -> Unit,
) {
    private var moves = 0

    /** A screen opened or closed: a lookup still running from before won't open its thread over it. */
    fun moved() {
        moves++
    }

    var notice by mutableStateOf<LinkNotice?>(null)
    var actions by mutableStateOf<Pair<MobileLink, String?>?>(null)
    /** The address being looked up after a tap, so its chip can say so. */
    var opening by mutableStateOf<String?>(null)
        private set
    private val peeks = mutableStateMapOf<String, MobileThreadPeek>()
    /** When each link's thread was last asked for, the most recent [KEPT] only. */
    private val asked = object : LinkedHashMap<String, Long>(16, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Long>) = size > KEPT
    }

    /** How a link's chip looks now. Reading it asks for an unlisted thread once, and the chip updates when it's known. */
    fun look(link: MobileLink, from: String?): LinkChipLook = when (link.kind) {
        MobileLinkKind.THREAD -> threadLook(link, from)
        MobileLinkKind.BOT -> {
            val bot = link.bot!!
            val row = view().bots.firstOrNull { it.bot.id == bot.bot }
            LinkChipLook(MousseIcons.bot, link.label ?: row?.bot?.name ?: "A bot", quiet = row == null)
        }
        MobileLinkKind.PAIR -> LinkChipLook(MousseIcons.link, link.label ?: "Pairing link")
        MobileLinkKind.OTHER -> LinkChipLook(MousseIcons.computer, link.label ?: "Mousse link", status = "On computer", quiet = true)
    }

    private fun threadLook(link: MobileLink, from: String?): LinkChipLook {
        val thread = link.thread!!
        val on = from.takeIf { thread.node == null }
        val listed = listed(thread.thread, on)
        val peek = if (listed == null) peek(thread.thread, on) else null
        val title = listed?.title ?: peek?.title
        val words = link.label ?: title ?: if (thread.node != null) "A thread on another computer" else "A thread"
        val status = threadStatus(listed?.activity ?: peek?.activity)
        if (opening == link.href) return LinkChipLook(MousseIcons.chat, words, "Opening", Tone.Neutral)
        return when (peek?.reach) {
            MobileThreadReach.NOT_HERE -> if (thread.node != null) {
                LinkChipLook(MousseIcons.computer, words, "Other computer", Tone.Neutral, quiet = true)
            } else {
                LinkChipLook(MousseIcons.lock, words, "Can’t open here", Tone.Neutral, quiet = true)
            }
            MobileThreadReach.UNREACHABLE, MobileThreadReach.REFUSED ->
                LinkChipLook(MousseIcons.offline, words, peek.failure?.label, Tone.Neutral, quiet = true)
            else -> LinkChipLook(MousseIcons.chat, words, status?.label ?: if (listed != null && listed in view().archived) "Archived" else null,
                status?.tone ?: Tone.Neutral)
        }
    }

    fun open(link: MobileLink, from: String?) {
        when (link.kind) {
            MobileLinkKind.THREAD -> openThread(link, from)
            MobileLinkKind.BOT -> {
                val bot = link.bot!!
                val row = view().bots.firstOrNull { it.bot.id == bot.bot && (from == null || it.computer == from) }
                    ?: view().bots.firstOrNull { it.bot.id == bot.bot }
                when {
                    row == null -> notice = LinkNotice(
                        link.label?.let { "@$it" } ?: "A bot",
                        "This bot isn’t shared with this phone. Open it in Mousse on your computer, or share it with this phone there.",
                        link.href,
                    )
                    !row.available -> notice = LinkNotice(row.bot.name, "${row.computerName} is offline, so ${row.bot.name}’s chat can’t open now.", link.href)
                    else -> openAbove(Above.Bot(row.computer, row.bot.id, row.bot.name))
                }
            }
            MobileLinkKind.PAIR -> pairWith(link.href)
            MobileLinkKind.OTHER -> notice = LinkNotice(
                "Open on your computer",
                "This link opens in Mousse on a computer, not on the phone.",
                link.href,
            )
        }
    }

    private fun openThread(link: MobileLink, from: String?) {
        val thread = link.thread!!
        val on = from.takeIf { thread.node == null }
        listed(thread.thread, on)?.let { row ->
            openAbove(Above.Thread(row.computer, row.id, row.title))
            return
        }
        if (opening == link.href) return
        opening = link.href
        val at = moves
        scope.launch {
            try {
                // A link opened from outside the app may come before any computer is connected: wait a little for one.
                var peek = links.peek(on, thread.thread)
                var waited = 0
                while (peek.reach == MobileThreadReach.UNREACHABLE && waited < 12 && connecting()) {
                    delay(500)
                    waited++
                    peek = links.peek(on, thread.thread)
                }
                keep(key(thread.thread, on), peek)
                // The person moved on while it was looked up: opening it now would land somewhere they didn't tap.
                if (moves != at) return@launch
                val computer = peek.computer
                val name = computer?.let { id -> view().computers.firstOrNull { it.id == id }?.name } ?: "Its computer"
                when (peek.reach) {
                    MobileThreadReach.READABLE -> openAbove(Above.Thread(computer!!, thread.thread,
                        peek.title ?: link.label ?: "Thread"))
                    MobileThreadReach.NOT_HERE -> notice = if (thread.node != null) LinkNotice(
                        "A thread on another computer",
                        "It’s on one of your computers this phone isn’t paired with, or that doesn’t share it. Open it in Mousse on that computer, or pair this phone with it.",
                        link.href,
                    ) else LinkNotice(
                        "Can’t open this thread here",
                        "${if (on != null) name else "No computer paired with this phone"} doesn’t let the phone read it. It may be private, part of a bot’s own work, or deleted. Open it in Mousse on your computer.",
                        link.href,
                    )
                    MobileThreadReach.UNREACHABLE -> notice = LinkNotice(
                        "Can’t reach ${if (computer != null) name else "your computers"}",
                        "${if (computer != null) name else "No paired computer"} is ${(peek.failure?.label ?: "offline").lowercase()} now. Try again when it’s connected.",
                        link.href,
                    )
                    MobileThreadReach.REFUSED -> notice = LinkNotice(
                        "Can’t open this thread here",
                        "$name refused this phone (${peek.failure?.label?.lowercase() ?: "access denied"}). Check this phone in Mousse on that computer, Settings, Devices.",
                        link.href,
                    )
                }
            } finally {
                opening = null
            }
        }
    }

    private fun connecting() = view().computers.any { it.kind == ComputerStatusKind.CONNECTING }

    private fun listed(thread: String, computer: String?) = view().let { home ->
        (home.threads + home.archived).firstOrNull { it.id == thread && (computer == null || it.computer == computer) && it.available }
    }

    /**
     * What is known of a thread, asking for it when it hasn't been asked for lately: a kept answer is asked for again
     * after [FRESH_MS], one that couldn't be had (offline, connecting) after [RETRY_MS].
     */
    private fun peek(thread: String, computer: String?): MobileThreadPeek? {
        val key = key(thread, computer)
        val known = peeks[key]
        val settled = known == null || known.reach == MobileThreadReach.READABLE || known.reach == MobileThreadReach.NOT_HERE
        val last = asked[key]
        val now = SystemClock.elapsedRealtime()
        if (last == null || now - last > if (settled) FRESH_MS else RETRY_MS) {
            asked[key] = now
            scope.launch { keep(key, links.peek(computer, thread)) }
        }
        return known
    }

    private fun keep(key: String, peek: MobileThreadPeek) {
        asked.putIfAbsent(key, SystemClock.elapsedRealtime())
        peeks[key] = peek
        peeks.keys.filter { it !in asked }.forEach { peeks.remove(it) }
    }

    private companion object {
        const val KEPT = 128
        const val FRESH_MS = 20_000L
        const val RETRY_MS = 3_000L
    }

    private fun key(thread: String, computer: String?) = "${computer.orEmpty()}\u001f$thread"
}

/** The sheets a [LinkOpener] shows: why a link didn't open, and a link's long-press actions. */
@Composable
internal fun LinkSheets(opener: LinkOpener) {
    opener.notice?.let { notice ->
        MousseSheet(notice.title, onDismiss = { opener.notice = null }, subtitle = notice.href) {
            SheetNote(notice.text)
            CopyLinkRow(notice.href) { opener.notice = null }
        }
    }
    opener.actions?.let { (link, from) ->
        val look = opener.look(link, from)
        LinkActionsSheet(look.label, link.href, onDismiss = { opener.actions = null },
            onOpen = { opener.open(link, from) })
    }
    LaunchedEffect(LinkInbox.pending) {
        LinkInbox.take()?.let { opener.open(it, null) }
    }
}

@Composable
private fun CopyLinkRow(href: String, done: () -> Unit) {
    val context = androidx.compose.ui.platform.LocalContext.current
    ListRow("Copy link", leading = { Icon(MousseIcons.copy, Mousse.colors.text) }, onClick = {
        val clipboard = context.getSystemService(android.content.Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager
        clipboard.setPrimaryClip(android.content.ClipData.newPlainText("Link", href))
        done()
    })
}

/** A link in text: its chip, opening through the home's [LinkOpener]; plain words where there is none. */
@Composable
internal fun MessageLink(link: MobileLink, modifier: Modifier = Modifier) {
    val opener = LocalLinkOpener.current ?: return
    val from = LocalLinkSource.current
    LinkChip(opener.look(link, from), onClick = { opener.open(link, from) }, onLongClick = { opener.actions = link to from },
        modifier = modifier, onClickLabel = when (link.kind) {
            MobileLinkKind.THREAD -> "Open thread"
            MobileLinkKind.BOT -> "Open chat"
            MobileLinkKind.PAIR -> "Open pairing"
            MobileLinkKind.OTHER -> "Open"
        })
}

/** Chips one block of text shows at most, as the core's `MAX_LINKS` for a message. */
private const val MAX_CHIPS = 8

/** The annotation [inline] puts on a `mousse://` link the core reads, carrying its address. */
internal const val MOUSSE_LINK = "mousse-link"

/**
 * A block of reply text whose `mousse://` links are chips ([MessageLink]) in the flow of the text, each as wide as its
 * words and as tall as a line and a half, so a link is something to tap rather than a few coloured letters. Text with no
 * such link, or outside a home ([LocalLinkOpener]), is drawn as before.
 */
@Composable
internal fun InlineText(source: String, style: TextStyle, color: Color, modifier: Modifier = Modifier) {
    val text = inline(source)
    val opener = LocalLinkOpener.current
    val marks = remember(text) { text.getStringAnnotations(MOUSSE_LINK, 0, text.length).sortedBy { it.start } }
    if (opener == null || marks.isEmpty()) {
        Text(text, modifier, style = style, color = color)
        return
    }
    val from = LocalLinkSource.current
    val width = rememberLinkChipWidth()
    val density = LocalDensity.current
    val links = remember(marks) {
        // A handful of chips at most, as the core's message_links: more stay tappable words, and are asked for nothing.
        val chips = HashSet<String>()
        marks.map { mark ->
            parseMousseLink(mark.item)?.takeIf { it.href in chips || chips.size < MAX_CHIPS }?.let { link ->
                chips += link.href
                // The link's own words name it, unless they are just its address again.
                val words = text.text.substring(mark.start, mark.end).trim().removePrefix("@")
                link.copy(label = words.takeIf { it.isNotEmpty() && !it.equals(mark.item, ignoreCase = true) } ?: link.label)
            }
        }
    }
    val looks = links.map { link -> link?.let { opener.look(it, from) } }
    val shown = withChips(text, marks) { n -> looks[n] != null }
    val chips = links.mapIndexedNotNull { n, link ->
        val look = looks[n] ?: return@mapIndexedNotNull null
        val wide = with(density) { width(look).toSp() }
        "link$n" to InlineTextContent(Placeholder(wide, 1.7.em, PlaceholderVerticalAlign.TextCenter)) {
            MessageLink(link!!)
        }
    }.toMap()
    // A long press on a chip is the chip's (Open, Copy link, Share): a line that holds chips isn't selectable, as the
    // reply's selection would take the press first. The message's Copy still copies all of it.
    DisableSelection {
        Text(shown, modifier, style = style, color = color, inlineContent = chips)
    }
}

/**
 * [text] with the link of each mark that [chip] picks swapped for inline content `link<n>`. A piece of no length is
 * never appended: it would still carry a link it touches, as a link of no length, and laying that out reads offset -1
 * and throws (a paragraph that starts with a chip did).
 */
internal fun withChips(text: AnnotatedString, marks: List<AnnotatedString.Range<String>>, chip: (Int) -> Boolean) =
    buildAnnotatedString {
        var at = 0
        marks.forEachIndexed { n, mark ->
            if (mark.start < at || mark.end <= mark.start) return@forEachIndexed
            if (mark.start > at) append(text.subSequence(at, mark.start))
            if (chip(n)) appendInlineContent("link$n", text.text.substring(mark.start, mark.end))
            else append(text.subSequence(mark.start, mark.end))
            at = mark.end
        }
        if (at < text.length) append(text.subSequence(at, text.length))
    }
