package work.mousse.mobile

import org.junit.Assert.assertEquals
import org.junit.Test

/** The rules for what a reply becomes on the phone. Each row is one input a reply can contain. */
class MarkdownParserTest {
    @Test
    fun blocks() {
        val cases: List<Pair<String, List<MdBlock>>> = listOf(
            "One line\nsame paragraph\n\nNext" to listOf(MdBlock.Paragraph("One line\nsame paragraph"), MdBlock.Paragraph("Next")),
            "## Plan ##" to listOf(MdBlock.Heading(2, "Plan")),
            "```kotlin\nval x = 1\n\nval y = 2\n```\nafter" to
                listOf(MdBlock.Code("kotlin", "val x = 1\n\nval y = 2"), MdBlock.Paragraph("after")),
            // A reply still streaming: the open fence runs to the end instead of swallowing nothing.
            "Here:\n```sh\nnpm run build" to listOf(MdBlock.Paragraph("Here:"), MdBlock.Code("sh", "npm run build")),
            "- one\n- two\n  continued\n  - nested" to listOf(
                MdBlock.Item("•", 0, "one"), MdBlock.Item("•", 0, "two continued"), MdBlock.Item("•", 1, "nested"),
            ),
            "1. first\n2) second" to listOf(MdBlock.Item("1.", 0, "first"), MdBlock.Item("2.", 0, "second")),
            "> quoted\n> more" to listOf(MdBlock.Quote("quoted\nmore")),
            "| a | b |\n|---|:--:|\n| 1 | 2 |" to listOf(MdBlock.Table(listOf("a", "b"), listOf(listOf("1", "2")))),
            "text\n\n---\n\nmore" to listOf(MdBlock.Paragraph("text"), MdBlock.Rule, MdBlock.Paragraph("more")),
            "a | b without divider" to listOf(MdBlock.Paragraph("a | b without divider")),
            // Image markup alone leaves no empty paragraph behind.
            "![screenshot](shot.png)\n\nAfter" to listOf(MdBlock.Paragraph("After")),
            // Task lists keep their state in the marker; an ordered item's brackets are its text.
            "- [ ] todo\n- [x] done\n1. [ ] not a task" to listOf(
                MdBlock.Item("[ ]", 0, "todo"), MdBlock.Item("[x]", 0, "done"), MdBlock.Item("1.", 0, "[ ] not a task"),
            ),
            // Math shows as its source, in a block of its own, whether it spans lines or not.
            "$$\na^2 + b^2\n$$\nafter" to listOf(MdBlock.Code("math", "a^2 + b^2"), MdBlock.Paragraph("after")),
            "$$ e = mc^2 $$" to listOf(MdBlock.Code("math", "e = mc^2")),
        )
        for ((input, expected) in cases) assertEquals(input, expected, parseMarkdown(input))
    }

    @Test
    fun inline() {
        val cases: List<Triple<String, String, List<MdSpan>>> = listOf(
            Triple("run `npm test` now", "run npm test now", listOf(MdSpan(4, 12, MdStyle.Code))),
            Triple("**bold** and *it*", "bold and it", listOf(MdSpan(0, 4, MdStyle.Bold), MdSpan(9, 11, MdStyle.Italic))),
            Triple("see [docs](https://x.y/z)", "see docs", listOf(MdSpan(4, 8, MdStyle.Link, "https://x.y/z"))),
            // Underscores inside names are not emphasis.
            Triple("snake_case_name stays", "snake_case_name stays", emptyList()),
            Triple("2 * 3 * 4", "2 * 3 * 4", emptyList()),
            Triple("~~gone~~", "gone", listOf(MdSpan(0, 4, MdStyle.Strike))),
            Triple("a \\*literal\\*", "a *literal*", emptyList()),
            Triple("`unclosed", "`unclosed", emptyList()),
            Triple("See ![the shot](a.png) here", "See here", emptyList()),
            Triple("![x](a.png) then [docs](d)", "then docs", listOf(MdSpan(5, 9, MdStyle.Link, "d"))),
            // Bare links end before the sentence's punctuation and keep a bracket they opened.
            Triple("see https://x.y/z.", "see https://x.y/z.", listOf(MdSpan(4, 17, MdStyle.Link, "https://x.y/z"))),
            Triple("(https://a.b/c_(d))", "(https://a.b/c_(d))", listOf(MdSpan(1, 18, MdStyle.Link, "https://a.b/c_(d)"))),
            Triple("a https:// b and xhttps://a.b", "a https:// b and xhttps://a.b", emptyList()),
            // Mousse addresses: bare, in <...>, or a link's target; the address in a link's own words is not a second link.
            Triple("open mousse://thread/t-1.", "open mousse://thread/t-1.", listOf(MdSpan(5, 24, MdStyle.Link, "mousse://thread/t-1"))),
            Triple("<mousse://bot/b-1> hi", "mousse://bot/b-1 hi", listOf(MdSpan(0, 16, MdStyle.Link, "mousse://bot/b-1"))),
            Triple("[Pair fix](mousse://thread/t-1)", "Pair fix", listOf(MdSpan(0, 8, MdStyle.Link, "mousse://thread/t-1"))),
            Triple("[mousse://thread/t-1](mousse://thread/t-1)", "mousse://thread/t-1", listOf(MdSpan(0, 19, MdStyle.Link, "mousse://thread/t-1"))),
            Triple("`mousse://thread/t-1`", "mousse://thread/t-1", listOf(MdSpan(0, 19, MdStyle.Code))),
            Triple("xmousse://thread/t-1 and mousse://thread/t-ü and mousse://", "xmousse://thread/t-1 and mousse://thread/t-ü and mousse://", emptyList()),
            // A pairing link counts only as a Markdown link, where someone chose to make it one.
            Triple("a mousse://pair#T1 or <mousse://pair#T1>", "a mousse://pair#T1 or <mousse://pair#T1>", emptyList()),
            Triple("[Pair](mousse://pair#T1)", "Pair", listOf(MdSpan(0, 4, MdStyle.Link, "mousse://pair#T1"))),
            Triple("(mousse://thread/t-1)s", "(mousse://thread/t-1)s", listOf(MdSpan(1, 20, MdStyle.Link, "mousse://thread/t-1"))),
            Triple("a_mousse://thread/t-1", "a_mousse://thread/t-1", emptyList()),
        )
        for ((input, text, spans) in cases) {
            val parsed = parseInline(input)
            assertEquals(input, text, parsed.text)
            assertEquals(input, spans, parsed.spans)
        }
    }

    @Test
    fun codeColours() {
        val k = CodeKind.Keyword
        val cases: List<Triple<String, String, List<CodeSpan>>> = listOf(
            Triple("kotlin", "val x = 1 // one", listOf(CodeSpan(0, 3, k), CodeSpan(8, 9, CodeKind.Number), CodeSpan(10, 16, CodeKind.Comment))),
            Triple("python", "def f(a):\n    return \"s\"  # c", listOf(
                CodeSpan(0, 3, k), CodeSpan(4, 5, CodeKind.Function), CodeSpan(14, 20, k), CodeSpan(21, 24, CodeKind.Str),
                CodeSpan(26, 29, CodeKind.Comment),
            )),
            // A JSON key is coloured apart from a value.
            Triple("json", "{\"a\": 1, \"b\": true}", listOf(
                CodeSpan(1, 4, CodeKind.Function), CodeSpan(6, 7, CodeKind.Number), CodeSpan(9, 12, CodeKind.Function),
                CodeSpan(14, 18, k),
            )),
            Triple("sql", "SELECT id FROM t -- c", listOf(CodeSpan(0, 6, k), CodeSpan(10, 14, k), CodeSpan(17, 21, CodeKind.Comment))),
            Triple("swift", "let s = Text(\"a\\\"b\")", listOf(CodeSpan(0, 3, k), CodeSpan(8, 12, CodeKind.Function), CodeSpan(13, 19, CodeKind.Str))),
            // No grammar, and blocks too large to colour, stay plain.
            Triple("", "val x = 1", emptyList()),
            Triple("kotlin", "val x = 1\n".repeat(MAX_HIGHLIGHT_LINES), emptyList()),
        )
        for ((language, code, spans) in cases) assertEquals("$language: $code", spans, highlightCode(language, code))
    }
}
