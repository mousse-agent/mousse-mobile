package work.mousse.mobile

import android.util.LruCache
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import uniffi.mousse_mobile_core.parseMousseLink
import kotlinx.coroutines.withContext

/**
 * Parsed replies, kept by their text so a row scrolled back, a thread opened again or a reply that streams on is never
 * parsed twice. Bounded by count and size: each entry counts its text, and at least 1 KB, against 4 MB.
 */
internal object MarkdownCache {
    private class Parsed(val blocks: List<MdBlock>)

    private val blocks = object : LruCache<String, Parsed>(4 * 1024 * 1024) {
        override fun sizeOf(key: String, value: Parsed) = maxOf(1024, key.length * 2)
    }
    private val inlines = object : LruCache<String, MdInline>(2 * 1024 * 1024) {
        override fun sizeOf(key: String, value: MdInline) = maxOf(256, key.length * 2)
    }
    private val code = object : LruCache<String, List<CodeSpan>>(2 * 1024 * 1024) {
        override fun sizeOf(key: String, value: List<CodeSpan>) = maxOf(256, key.length * 2)
    }

    fun peek(text: String): List<MdBlock>? = blocks.get(text)?.blocks

    /** Parses [text] with every inline and code block in it; call off the main thread. */
    fun parse(text: String): List<MdBlock> {
        peek(text)?.let { return it }
        val parsed = parseMarkdown(text)
        for (block in parsed) when (block) {
            is MdBlock.Paragraph -> inline(block.text)
            is MdBlock.Heading -> inline(block.text)
            is MdBlock.Item -> inline(block.text)
            is MdBlock.Quote -> parse(block.text)
            is MdBlock.Table -> (block.header + block.rows.flatten()).forEach(::inline)
            is MdBlock.Code -> highlight(block.language, block.code)
            MdBlock.Rule -> Unit
        }
        blocks.put(text, Parsed(parsed))
        return parsed
    }

    fun inline(source: String): MdInline = inlines.get(source) ?: parseInline(source).also { inlines.put(source, it) }

    fun highlight(language: String, source: String): List<CodeSpan> {
        val key = language + "\u0000" + source
        return code.get(key) ?: highlightCode(language, source).also { code.put(key, it) }
    }

    /** Parses replies ahead of drawing them, so scrolling finds them ready. */
    suspend fun warm(texts: List<String>) = withContext(Dispatchers.Default) {
        for (text in texts) if (text.isNotEmpty()) parse(text)
    }
}

/** A short reply met before the background pass reached it is parsed in place: well under a millisecond. */
private const val PARSE_IN_PLACE_CHARS = 1500

/**
 * The blocks of [text], parsed off the main thread. While a reply streams, the last parse stays on screen until the
 * next one is ready, so it grows without flicker.
 */
@Composable
private fun rememberBlocks(text: String): List<MdBlock> {
    val cached = MarkdownCache.peek(text)
    var shown by remember { mutableStateOf<List<MdBlock>?>(null) }
    LaunchedEffect(text) {
        if (cached == null) shown = withContext(Dispatchers.Default) { MarkdownCache.parse(text) }
    }
    return cached ?: shown ?: if (text.length <= PARSE_IN_PLACE_CHARS) MarkdownCache.parse(text) else listOf(MdBlock.Paragraph(text))
}

/** A reply drawn the way desktop's `.an-markdown` draws it: no bubble, 10dp between blocks. */
@Composable
internal fun Markdown(
    text: String,
    modifier: Modifier = Modifier,
    color: Color = Mousse.colors.textReply,
    style: TextStyle = Mousse.type.body,
    streaming: Boolean = false,
) {
    val blocks = rememberBlocks(text)
    Column(modifier, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        for (block in blocks) when (block) {
            is MdBlock.Paragraph -> InlineText(block.text, style, color)
            is MdBlock.Heading -> InlineText(
                block.text,
                style = style.copy(
                    fontSize = when (block.level) { 1 -> 21.sp; 2 -> 19.sp; 3 -> 17.sp; else -> style.fontSize },
                    lineHeight = when (block.level) { 1 -> 27.sp; 2 -> 25.sp; else -> style.lineHeight },
                    fontWeight = FontWeight.SemiBold,
                ),
                color = Mousse.colors.text,
                modifier = Modifier.padding(top = if (block.level <= 2) 6.dp else 2.dp).semantics { heading() },
            )
            is MdBlock.Item -> Row(Modifier.padding(start = (block.depth * 18).dp)) {
                when (block.marker) {
                    "[ ]", "[x]" -> TaskBox(block.marker == "[x]", style)
                    else -> Text(block.marker, style = style, color = Mousse.colors.textMuted,
                        modifier = Modifier.width(if (block.marker == "•") 18.dp else 26.dp))
                }
                InlineText(
                    block.text, style,
                    if (block.marker == "[x]") Mousse.colors.textSecondary else color,
                    Modifier.weight(1f),
                )
            }
            is MdBlock.Code -> CodeBlock(block.language, block.code, highlighted = !streaming || block !== blocks.last())
            is MdBlock.Quote -> Row(Modifier.height(IntrinsicSize.Min)) {
                Box(Modifier.width(2.dp).fillMaxHeight().background(Mousse.colors.textSecondary.fade(0.35f)))
                Spacer(Modifier.width(12.dp))
                Markdown(block.text, color = Mousse.colors.textSecondary, style = style)
            }
            is MdBlock.Table -> MarkdownTable(block, style)
            MdBlock.Rule -> Box(Modifier.fillMaxWidth().padding(vertical = 4.dp).height(1.dp).background(Mousse.colors.line))
        }
    }
}

/** A task list's box: desktop's 16dp checkbox, filled with a check when done. */
@Composable
private fun TaskBox(done: Boolean, style: TextStyle) {
    val c = Mousse.colors
    val shape = RoundedCornerShape(4.dp)
    Box(Modifier.width(26.dp).padding(top = 3.dp)) {
        Box(
            Modifier.size(16.dp).clip(shape)
                .background(if (done) c.accentDeep else Color.Transparent)
                .border(1.5.dp, if (done) c.accentDeep else c.textSecondary.fade(0.6f), shape)
                .semantics { contentDescription = if (done) "Done" else "Not done" },
            contentAlignment = Alignment.Center,
        ) { if (done) Icon(MousseIcons.check, Color.White, size = 12.dp, weight = 2.6f) }
    }
}

@Composable
internal fun inline(source: String): AnnotatedString {
    val c = Mousse.colors
    val mono = Mousse.type.mono
    return remember(source, c, mono) {
        val parsed = MarkdownCache.inline(source)
        buildAnnotatedString {
            append(parsed.text)
            for (span in parsed.spans) when (span.style) {
                MdStyle.Bold -> addStyle(SpanStyle(fontWeight = FontWeight.SemiBold, color = c.text), span.start, span.end)
                MdStyle.Italic -> addStyle(SpanStyle(fontStyle = FontStyle.Italic), span.start, span.end)
                MdStyle.Strike -> addStyle(SpanStyle(textDecoration = TextDecoration.LineThrough), span.start, span.end)
                MdStyle.Code -> addStyle(SpanStyle(fontFamily = mono, fontSize = 0.88.em, background = c.pressed, color = c.text), span.start, span.end)
                MdStyle.Link -> {
                    val url = span.url.orEmpty()
                    val link = LinkAnnotation.Url(url, TextLinkStyles(SpanStyle(color = c.accentText)))
                    when {
                        url.startsWith("http://") || url.startsWith("https://") -> addLink(link, span.start, span.end)
                        // A Mousse address the core reads is a place in the app: a chip in InlineText, and a link the
                        // screen's UriHandler opens in the app where text has no chips (ThreadLinks.kt).
                        url.startsWith(MOUSSE_SCHEME, ignoreCase = true) -> if (parseMousseLink(url) != null) {
                            addStringAnnotation(MOUSSE_LINK, url, span.start, span.end)
                            addLink(link, span.start, span.end)
                        }
                        else -> addStyle(SpanStyle(color = c.accentText), span.start, span.end)
                    }
                }
            }
        }
    }
}

/**
 * Desktop's code block: a quiet sunken card with the language and Copy code on top, and code in its syntax colours
 * that scrolls sideways. Math and Mermaid show their source, labelled, as the phone has no renderer for them. A block
 * still streaming in stays plain until it is complete.
 */
@Composable
internal fun CodeBlock(language: String, code: String, modifier: Modifier = Modifier, highlighted: Boolean = true) {
    val c = Mousse.colors
    val mono = Mousse.type.mono
    val label = when (language.lowercase()) {
        "" -> "code"
        "math", "latex", "tex" -> "math"
        "mermaid" -> "mermaid diagram"
        else -> language
    }
    val coloured = remember(language, code, c, highlighted) {
        val spans = if (highlighted) MarkdownCache.highlight(language, code) else emptyList()
        buildAnnotatedString {
            append(code.ifEmpty { " " })
            for (span in spans) addStyle(
                SpanStyle(
                    color = when (span.kind) {
                        CodeKind.Keyword -> c.codeKeyword
                        CodeKind.Str -> c.codeString
                        CodeKind.Comment -> c.codeComment
                        CodeKind.Number -> c.codeNumber
                        CodeKind.Function -> c.codeFunction
                        CodeKind.Type -> c.codeType
                    },
                    fontStyle = if (span.kind == CodeKind.Comment) FontStyle.Italic else null,
                    fontFamily = mono,
                ),
                span.start, span.end,
            )
        }
    }
    Column(modifier.fillMaxWidth().clip(MousseShapes.code).background(c.sunken)) {
        Row(Modifier.fillMaxWidth().padding(start = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(label, style = Mousse.type.codeSmall, color = c.textMuted, modifier = Modifier.weight(1f))
            CopyButton("Copy code") { code }
        }
        Text(
            coloured,
            style = Mousse.type.code,
            color = c.text,
            softWrap = false,
            modifier = Modifier.scrollsSideways().horizontalScroll(rememberScrollState()).padding(start = 14.dp, end = 14.dp, bottom = 12.dp),
        )
    }
}

@Composable
private fun MarkdownTable(table: MdBlock.Table, style: TextStyle) {
    val c = Mousse.colors
    val columns = maxOf(table.header.size, table.rows.maxOfOrNull { it.size } ?: 0)
    val widths = remember(table) {
        (0 until columns).map { index ->
            val longest = (listOf(table.header) + table.rows).maxOf { it.getOrNull(index)?.length ?: 0 }
            (longest * 8 + 24).coerceIn(64, 240).dp
        }
    }
    Column(Modifier.scrollsSideways().horizontalScroll(rememberScrollState())) {
        (listOf(table.header) + table.rows).forEachIndexed { rowIndex, row ->
            Row(Modifier.padding(vertical = 7.dp)) {
                widths.forEachIndexed { index, width ->
                    Text(
                        inline(row.getOrNull(index).orEmpty()),
                        style = style.copy(fontSize = 14.sp, lineHeight = 20.sp, fontWeight = if (rowIndex == 0) FontWeight.SemiBold else null),
                        color = if (rowIndex == 0) c.text else c.textReply,
                        modifier = Modifier.widthIn(min = width, max = width).padding(end = 12.dp),
                    )
                }
            }
            Box(Modifier.width(widths.fold(0.dp) { a, b -> a + b }).height(1.dp).background(if (rowIndex == 0) c.lineStrong else c.line))
        }
    }
}
