package work.mousse.mobile

/**
 * Markdown blocks the phone draws. Unclosed code fences (a reply still streaming) run to the end. A task item's marker
 * is `[ ]` or `[x]`; a `$$` block is code in the language `math`, shown as its source.
 */
internal sealed interface MdBlock {
    data class Paragraph(val text: String) : MdBlock
    data class Heading(val level: Int, val text: String) : MdBlock
    data class Item(val marker: String, val depth: Int, val text: String) : MdBlock
    data class Code(val language: String, val code: String) : MdBlock
    data class Quote(val text: String) : MdBlock
    data class Table(val header: List<String>, val rows: List<List<String>>) : MdBlock
    data object Rule : MdBlock
}

internal enum class MdStyle { Bold, Italic, Code, Strike, Link }

internal data class MdSpan(val start: Int, val end: Int, val style: MdStyle, val url: String? = null)

/** Plain text with styled ranges, so each platform can build its own attributed text. */
internal data class MdInline(val text: String, val spans: List<MdSpan>)

private val fence = Regex("^\\s{0,3}(```+|~~~+)\\s*([\\w+#.-]*).*$")
private val heading = Regex("^\\s{0,3}(#{1,6})\\s+(.*?)\\s*#*\\s*$")
private val item = Regex("^(\\s*)([-*+]|\\d{1,3}[.)])\\s+(.*)$")
private val rule = Regex("^\\s{0,3}([-*_])(\\s*\\1){2,}\\s*$")
private val tableDivider = Regex("^\\s*\\|?\\s*:?-{2,}:?\\s*(\\|\\s*:?-{2,}:?\\s*)*\\|?\\s*$")
private val task = Regex("^\\[([ xX])]\\s+(.*)$")

internal fun parseMarkdown(source: String): List<MdBlock> {
    val lines = source.replace("\r\n", "\n").split('\n')
    val blocks = mutableListOf<MdBlock>()
    val paragraph = StringBuilder()
    fun flush() {
        // A paragraph of nothing but image markup is left out: the phone shows a message's pictures as thumbnails.
        if (parseInline(paragraph.toString()).text.isNotBlank()) blocks += MdBlock.Paragraph(paragraph.toString().trim())
        paragraph.clear()
    }
    var i = 0
    while (i < lines.size) {
        val line = lines[i]
        val open = fence.matchEntire(line)
        if (open != null) {
            flush()
            val marker = open.groupValues[1]
            val code = StringBuilder()
            i++
            while (i < lines.size && !lines[i].trimStart().startsWith(marker)) {
                if (code.isNotEmpty()) code.append('\n')
                code.append(lines[i])
                i++
            }
            blocks += MdBlock.Code(open.groupValues[2], code.toString())
            i++
            continue
        }
        if (line.trim().startsWith("$$")) {
            flush()
            val first = line.trim().removePrefix("$$")
            if (first.trimEnd().endsWith("$$") && first.isNotBlank()) {
                blocks += MdBlock.Code("math", first.trimEnd().removeSuffix("$$").trim())
                i++
                continue
            }
            val math = StringBuilder(first.trim())
            i++
            while (i < lines.size && !lines[i].trim().startsWith("$$")) {
                if (math.isNotEmpty()) math.append('\n')
                math.append(lines[i])
                i++
            }
            blocks += MdBlock.Code("math", math.toString())
            i++
            continue
        }
        if (line.isBlank()) { flush(); i++; continue }
        val head = heading.matchEntire(line)
        if (head != null) {
            flush()
            blocks += MdBlock.Heading(head.groupValues[1].length, head.groupValues[2])
            i++
            continue
        }
        if (rule.matches(line)) { flush(); blocks += MdBlock.Rule; i++; continue }
        if (line.trimStart().startsWith(">")) {
            flush()
            val quote = StringBuilder()
            while (i < lines.size && lines[i].trimStart().startsWith(">")) {
                if (quote.isNotEmpty()) quote.append('\n')
                quote.append(lines[i].trimStart().removePrefix(">").removePrefix(" "))
                i++
            }
            blocks += MdBlock.Quote(quote.toString())
            continue
        }
        if (line.contains('|') && i + 1 < lines.size && tableDivider.matches(lines[i + 1])) {
            flush()
            val header = cells(line)
            val rows = mutableListOf<List<String>>()
            i += 2
            while (i < lines.size && lines[i].contains('|') && lines[i].isNotBlank()) {
                rows += cells(lines[i])
                i++
            }
            blocks += MdBlock.Table(header, rows)
            continue
        }
        val bullet = item.matchEntire(line)
        if (bullet != null) {
            flush()
            val raw = bullet.groupValues[2]
            val checked = if (raw[0].isDigit()) null else task.matchEntire(bullet.groupValues[3])
            val marker = when {
                checked != null -> if (checked.groupValues[1] == " ") "[ ]" else "[x]"
                raw[0].isDigit() -> raw.dropLast(1) + "."
                else -> "•"
            }
            val text = StringBuilder(checked?.groupValues?.get(2) ?: bullet.groupValues[3])
            i++
            // Lazy continuation lines join the item.
            while (i < lines.size && lines[i].isNotBlank() && item.matchEntire(lines[i]) == null &&
                fence.matchEntire(lines[i]) == null && lines[i].startsWith("  ")
            ) {
                text.append(' ').append(lines[i].trim())
                i++
            }
            blocks += MdBlock.Item(marker, bullet.groupValues[1].replace("\t", "    ").length / 2, text.toString())
            continue
        }
        if (paragraph.isNotEmpty()) paragraph.append('\n')
        paragraph.append(line.trimEnd())
        i++
    }
    flush()
    return blocks
}

private fun cells(line: String): List<String> =
    line.trim().removePrefix("|").removeSuffix("|").split('|').map { it.trim() }

/**
 * Inline styles: `code`, **bold**, *italic* / _italic_, ~~strike~~, [links](url), bare http(s) links, and bare or
 * `<…>` `mousse://` addresses (which the core checks before they show as a link, MessageLinks.kt).
 */
internal fun parseInline(source: String): MdInline {
    val out = StringBuilder()
    val spans = mutableListOf<MdSpan>()
    fun scan(text: String, outer: Set<MdStyle>) {
        var i = 0
        while (i < text.length) {
            val c = text[i]
            if (c == '\\' && i + 1 < text.length && text[i + 1] in "\\`*_~[]()#>!-") {
                out.append(text[i + 1]); i += 2; continue
            }
            if (c == '`') {
                val end = text.indexOf('`', i + 1)
                if (end > i + 1) {
                    val start = out.length
                    out.append(text, i + 1, end)
                    spans += MdSpan(start, out.length, MdStyle.Code)
                    i = end + 1
                    continue
                }
            }
            if (c == '!' && i + 1 < text.length && text[i + 1] == '[') {
                // Image markup: the phone cannot fetch it, so it is dropped with one of the spaces around it.
                val close = text.indexOf("](", i + 2)
                val end = if (close > 0) text.indexOf(')', close + 2) else -1
                if (close > i && end > close) {
                    i = end + 1
                    if (i < text.length && text[i] == ' ' && (out.isEmpty() || out.last() == ' ')) i++
                    continue
                }
            }
            if (c == 'h' && boundary(text, i - 1) && (text.startsWith("https://", i) || text.startsWith("http://", i))) {
                var end = i
                while (end < text.length && !text[end].isWhitespace() && text[end] != '<') end++
                // Trailing punctuation ends the sentence, not the link; a closing bracket stays when the link opened it.
                while (end > i) {
                    val last = text[end - 1]
                    val url = text.substring(i, end)
                    if (last in ".,;:!?'\"" || (last == ')' && url.count { it == '(' } < url.count { it == ')' })) end-- else break
                }
                val url = text.substring(i, end)
                if (url.length > url.indexOf("//") + 2) {
                    val start = out.length
                    out.append(url)
                    spans += MdSpan(start, out.length, MdStyle.Link, url)
                    i = end
                    continue
                }
            }
            if ((c == 'm' || c == 'M') && MdStyle.Link !in outer && boundary(text, i - 1) &&
                text.startsWith(MOUSSE_SCHEME, i, ignoreCase = true)
            ) {
                val end = bareMousseEnd(text, i)
                if (end > i) {
                    val start = out.length
                    out.append(text, i, end)
                    spans += MdSpan(start, out.length, MdStyle.Link, text.substring(i, end))
                    i = end
                    continue
                }
            }
            if (c == '<' && MdStyle.Link !in outer && text.startsWith(MOUSSE_SCHEME, i + 1, ignoreCase = true)) {
                val end = bareMousseEnd(text, i + 1)
                if (end > i + 1 && end < text.length && text[end] == '>') {
                    val start = out.length
                    out.append(text, i + 1, end)
                    spans += MdSpan(start, out.length, MdStyle.Link, text.substring(i + 1, end))
                    i = end + 1
                    continue
                }
            }
            if (c == '[') {
                val close = text.indexOf("](", i + 1)
                val end = if (close > 0) text.indexOf(')', close + 2) else -1
                if (close > i && end > close) {
                    val start = out.length
                    scan(text.substring(i + 1, close), outer + MdStyle.Link)
                    spans += MdSpan(start, out.length, MdStyle.Link, text.substring(close + 2, end).trim())
                    i = end + 1
                    continue
                }
            }
            val pair = when {
                text.startsWith("**", i) -> "**" to MdStyle.Bold
                text.startsWith("__", i) && boundary(text, i - 1) -> "__" to MdStyle.Bold
                text.startsWith("~~", i) -> "~~" to MdStyle.Strike
                c == '*' && i + 1 < text.length && !text[i + 1].isWhitespace() -> "*" to MdStyle.Italic
                c == '_' && boundary(text, i - 1) && i + 1 < text.length && !text[i + 1].isWhitespace() -> "_" to MdStyle.Italic
                else -> null
            }
            if (pair != null) {
                val (mark, style) = pair
                var end = text.indexOf(mark, i + mark.length)
                while (end > 0 && mark == "_" && !boundary(text, end + 1)) end = text.indexOf(mark, end + 1)
                if (end > i + mark.length && !text[end - 1].isWhitespace()) {
                    val start = out.length
                    scan(text.substring(i + mark.length, end), outer + style)
                    spans += MdSpan(start, out.length, style)
                    i = end + mark.length
                    continue
                }
            }
            out.append(c)
            i++
        }
    }
    scan(source, emptySet())
    return MdInline(out.toString(), spans.sortedBy { it.start })
}

private fun boundary(text: String, index: Int) = index !in text.indices || !text[index].isLetterOrDigit()

internal const val MOUSSE_SCHEME = "mousse://"

/**
 * Where a bare `mousse://` address that starts at [start] ends, with the core's rule (`core/src/links.rs`,
 * `address_end`): the run of characters an address may hold, without the punctuation that ends a sentence. [start]
 * when it is cut short by a letter outside ASCII (`mousse://thread/t-ü`), which makes it other text.
 */
internal fun mousseAddressEnd(text: String, start: Int): Int {
    var end = start
    val limit = minOf(text.length, start + 4097)
    while (end < limit) {
        val ch = text[end]
        if (ch.code !in 0x21..0x7e || ch in "<>[]`\"'()") break
        end++
    }
    if (end - start > 4096) return start
    while (end > start + MOUSSE_SCHEME.length && text[end - 1] in ".,;:!?)*~") end--
    if (end < text.length && text[end].isLetterOrDigit()) return start
    return if (end > start + MOUSSE_SCHEME.length) end else start
}

/**
 * Where a bare or `<…>` Mousse address that starts at [start] ends, [start] when there is none. As in the core
 * (`message_links`), only a thread or bot address counts outside a Markdown link: a pairing link or another kind shows
 * as a link only where someone wrote it as one.
 */
internal fun bareMousseEnd(text: String, start: Int): Int {
    // As the core, an address starts a word: not after a letter, a digit or `_`.
    if (start > 0 && text[start - 1] == '_') return start
    val host = start + MOUSSE_SCHEME.length
    val named = text.startsWith("thread/", host, ignoreCase = true) || text.startsWith("bot/", host, ignoreCase = true)
    return if (named) mousseAddressEnd(text, start) else start
}
