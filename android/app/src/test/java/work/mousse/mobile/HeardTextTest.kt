package work.mousse.mobile

import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import org.junit.Assert.assertEquals
import org.junit.Test

/** Dictated words go in where the caret was, with a space where they would touch typed words. */
class HeardTextTest {
    @Test
    fun heard_words_go_in_at_the_caret_and_the_caret_follows_them() {
        val typed = TextFieldValue("Check before release", TextRange(6))
        val heard = withHeard(typed, "the notes")
        assertEquals("Check the notes before release", heard.text)
        assertEquals(TextRange("Check the notes".length), heard.selection)
    }

    @Test
    fun heard_words_replace_a_selection_and_fill_an_empty_field() {
        assertEquals("Ship it", withHeard(TextFieldValue("Ship that", TextRange(5, 9)), "it").text)
        assertEquals("Hello there", withHeard(TextFieldValue(""), "Hello there").text)
        assertEquals("Typed ", withHeard(TextFieldValue("Typed "), "").text)
    }
}

/** Emoji go in at the caret, and backspace takes off one whole emoji, flag or family. */
class EmojiTextTest {
    @Test
    fun a_pick_goes_in_at_the_caret_or_over_the_selection() {
        assertEquals(TextFieldValue("Ship 🚀 it", TextRange(7)), withTyped(TextFieldValue("Ship  it", TextRange(5)), "🚀"))
        assertEquals("Ship 🚀", withTyped(TextFieldValue("Ship it", TextRange(5, 7)), "🚀").text)
    }

    @Test
    fun backspace_takes_off_one_whole_character() {
        val family = "👨‍👩‍👧"
        val flag = "🇮🇳"
        assertEquals(TextFieldValue("Hi ", TextRange(3)), withBackspace(TextFieldValue("Hi $family", TextRange(3 + family.length))))
        assertEquals(TextFieldValue("Hi $family", TextRange(3 + family.length)),
            withBackspace(TextFieldValue("Hi $family$flag", TextRange(3 + family.length + flag.length))))
        assertEquals("Hi", withBackspace(TextFieldValue("Hi!", TextRange(3))).text)
        assertEquals(TextFieldValue("Hi", TextRange(0)), withBackspace(TextFieldValue("Hi", TextRange(0))))
        assertEquals("Ha", withBackspace(TextFieldValue("Hola", TextRange(1, 3))).text)
    }

    @Test
    fun a_character_keeps_its_marks_joiners_and_pairs() {
        fun last(text: String) = text.substring(characterStart(text, text.length))
        assertEquals("❤️", last("ok ❤️"))
        assertEquals("👍🏽", last("ok 👍🏽"))
        assertEquals("🏳️‍🌈", last("ok 🏳️‍🌈"))
        assertEquals("1️⃣", last("ok 1️⃣"))
        assertEquals("🏴󠁧󠁢󠁳󠁣󠁴󠁿", last("ok 🏴󠁧󠁢󠁳󠁣󠁴󠁿"))
        assertEquals("🇺🇸", last("🇮🇳🇺🇸"))
        assertEquals("e\u0301", last("cafe\u0301"))
        assertEquals("🥲", last("🥲"))
        assertEquals(0, characterStart("", 0))
    }
}
