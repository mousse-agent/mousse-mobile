package work.mousse.mobile

import android.speech.SpeechRecognizer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

/** The phone's recognizer errors become the fixed kinds, and a session goes on until Done. */
class DictationTest {
    /** Every error code SpeechRecognizer defines (Android 7 to 16), and one from a newer Android. */
    private val codes = listOf(
        SpeechRecognizer.ERROR_NETWORK_TIMEOUT to DictationError.Network,
        SpeechRecognizer.ERROR_NETWORK to DictationError.Network,
        SpeechRecognizer.ERROR_AUDIO to DictationError.Failed,
        SpeechRecognizer.ERROR_SERVER to DictationError.Network,
        SpeechRecognizer.ERROR_CLIENT to DictationError.Failed,
        SpeechRecognizer.ERROR_SPEECH_TIMEOUT to DictationError.NoSpeech,
        SpeechRecognizer.ERROR_NO_MATCH to DictationError.NoSpeech,
        SpeechRecognizer.ERROR_RECOGNIZER_BUSY to DictationError.Busy,
        SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS to DictationError.PermissionDenied,
        SpeechRecognizer.ERROR_TOO_MANY_REQUESTS to DictationError.Busy,
        SpeechRecognizer.ERROR_SERVER_DISCONNECTED to DictationError.Failed,
        SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED to DictationError.Unavailable,
        SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE to DictationError.Unavailable,
        SpeechRecognizer.ERROR_CANNOT_CHECK_SUPPORT to DictationError.Unavailable,
        SpeechRecognizer.ERROR_CANNOT_LISTEN_TO_DOWNLOAD_EVENTS to DictationError.Failed,
        99 to DictationError.Failed,
    )

    private fun wrongRows(map: (Int) -> DictationError) =
        codes.filter { (code, kind) -> map(code) != kind }.map { it.first }

    @Test
    fun everyRecognizerErrorHasAFixedKind() {
        assertEquals(emptyList<Int>(), wrongRows(::dictationError))
    }

    @Test
    fun theTableCatchesAWrongMapping() {
        // Must-fail control: the same table rejects a mapping that calls everything "failed", and one that tells a
        // person with no connection that nothing was said.
        assertNotEquals(emptyList<Int>(), wrongRows { DictationError.Failed })
        assertEquals(
            listOf(SpeechRecognizer.ERROR_NETWORK),
            wrongRows { if (it == SpeechRecognizer.ERROR_NETWORK) DictationError.NoSpeech else dictationError(it) },
        )
    }

    @Test
    fun aSessionListensUntilDoneAndNeverLosesWords() {
        val noMatch = SpeechRecognizer.ERROR_NO_MATCH
        val network = SpeechRecognizer.ERROR_NETWORK
        val noLanguage = SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE
        val stopped = SpeechRecognizer.ERROR_CLIENT
        // heard so far, the recognizer's error (null: results), Done tapped, a next way to listen -> what happens
        val rows = listOf(
            Case("Can you check", null, false, true, AfterStop.Listen), // a sentence ended: listen for the next
            Case("Can you check", null, true, true, AfterStop.End("Can you check", null)),
            Case("", noMatch, false, true, AfterStop.End(null, DictationError.NoSpeech)), // nothing said at all
            Case("Can you check", noMatch, false, true, AfterStop.Listen), // a pause between sentences
            Case("Can you check", noMatch, true, true, AfterStop.End("Can you check", null)),
            Case("", noMatch, true, true, AfterStop.End(null, DictationError.NoSpeech)),
            Case("Can you check", stopped, true, false, AfterStop.End("Can you check", null)), // the answer to Done
            Case("", stopped, false, false, AfterStop.End(null, DictationError.Failed)),
            Case("Can you check", network, false, false, AfterStop.End("Can you check", DictationError.Network)),
            Case("", noLanguage, false, true, AfterStop.FallBack), // no language pack: on-device, then offline, then online
            Case("", noLanguage, false, false, AfterStop.End(null, DictationError.Unavailable)), // online lacks it too
            Case("Can you check", noLanguage, false, true, AfterStop.End("Can you check", DictationError.Unavailable)),
            Case("  ", null, true, true, AfterStop.End(null, DictationError.NoSpeech)), // Done before a word
        )
        for (row in rows) {
            assertEquals(row.toString(), row.then, afterStop(row.heard, row.error, row.finishing, row.onDevice))
        }
    }

    private data class Case(val heard: String, val error: Int?, val finishing: Boolean, val onDevice: Boolean, val then: AfterStop)
}
