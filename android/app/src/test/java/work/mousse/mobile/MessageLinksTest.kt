package work.mousse.mobile

import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.buildAnnotatedString
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Text with `mousse://` links as chips: no piece of it may carry a link of no length, which Compose can't lay out. */
class MessageLinksTest {
    private fun reply(vararg parts: Pair<String, String?>) = buildAnnotatedString {
        for ((words, url) in parts) {
            val start = length
            append(words)
            if (url != null) {
                addStringAnnotation(MOUSSE_LINK, url, start, length)
                addLink(LinkAnnotation.Url(url), start, length)
            }
        }
    }

    private val cases = listOf(
        // A paragraph that starts with a link (the crash), ends with one, and has two side by side.
        reply("Open thread" to "mousse://thread/t1", " to see it" to null),
        reply("See " to null, "the notes" to "mousse://thread/t2"),
        reply("one" to "mousse://thread/a", "two" to "mousse://bot/b", " and words" to null),
    )

    @Test
    fun noPieceCarriesALinkOfNoLength() {
        for (text in cases) for (chipped in listOf(true, false)) {
            val marks = text.getStringAnnotations(MOUSSE_LINK, 0, text.length).sortedBy { it.start }
            val shown = withChips(text, marks) { chipped }
            val empty = shown.getLinkAnnotations(0, shown.length).filter { it.end <= it.start }
            assertTrue("\"${text.text}\" (chips $chipped) has links of no length: $empty", empty.isEmpty())
            assertEquals(text.text, shown.text)
        }
    }

    @Test
    fun aChippedLinkBecomesItsInlineContent() {
        val text = cases[0]
        val marks = text.getStringAnnotations(MOUSSE_LINK, 0, text.length)
        val shown = withChips(text, marks) { true }
        assertEquals(listOf("link0"), shown.getStringAnnotations(0, shown.length).map { it.item }.filter { it.startsWith("link") })
        assertTrue(shown.getLinkAnnotations(0, shown.length).isEmpty())
    }
}
