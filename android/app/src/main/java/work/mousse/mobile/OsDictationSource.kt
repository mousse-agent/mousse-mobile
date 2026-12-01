package work.mousse.mobile

import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer

/** The fixed kind for a [SpeechRecognizer] error code. Codes from a newer Android are [DictationError.Failed]. */
internal fun dictationError(code: Int): DictationError = when (code) {
    SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> DictationError.PermissionDenied
    SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED,
    SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE,
    SpeechRecognizer.ERROR_CANNOT_CHECK_SUPPORT -> DictationError.Unavailable
    SpeechRecognizer.ERROR_NO_MATCH,
    SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> DictationError.NoSpeech
    SpeechRecognizer.ERROR_NETWORK,
    SpeechRecognizer.ERROR_NETWORK_TIMEOUT,
    SpeechRecognizer.ERROR_SERVER -> DictationError.Network
    SpeechRecognizer.ERROR_RECOGNIZER_BUSY,
    SpeechRecognizer.ERROR_TOO_MANY_REQUESTS -> DictationError.Busy
    // ERROR_AUDIO, ERROR_CLIENT, ERROR_SERVER_DISCONNECTED (the recognition service went away, not the network),
    // ERROR_CANNOT_LISTEN_TO_DOWNLOAD_EVENTS and codes from a newer Android.
    else -> DictationError.Failed
}

/** What the OS source does when the recognizer stops after one stretch of speech. */
internal sealed interface AfterStop {
    /** Keep listening for the next sentence: the person hasn't tapped Done. */
    data object Listen : AfterStop
    /** This recognizer lacks the language: try the next way of listening ([Listening]). */
    data object FallBack : AfterStop
    /** End the session, keeping [text] when there is any and saying why when it stopped early. */
    data class End(val text: String?, val error: DictationError?) : AfterStop
}

/**
 * The recognizer ends each stretch of speech by itself after a short silence; dictation goes on until Done, as on
 * desktop. [heard] is all the text of the session so far, [error] the recognizer's code (null for results).
 */
internal fun afterStop(heard: String, error: Int?, finishing: Boolean, canFallBack: Boolean): AfterStop {
    val text = heard.trim().ifEmpty { null }
    val kind = error?.let(::dictationError)
    return when {
        kind == null -> when {
            !finishing -> AfterStop.Listen
            text == null -> AfterStop.End(null, DictationError.NoSpeech)
            else -> AfterStop.End(text, null)
        }
        canFallBack && text == null && !finishing &&
            (error == SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED || error == SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE) ->
            AfterStop.FallBack
        // Silence, or the recognizer's answer to being stopped: a pause between sentences, or nothing said at all.
        kind == DictationError.NoSpeech || (finishing && error == SpeechRecognizer.ERROR_CLIENT) -> when {
            text == null -> AfterStop.End(null, DictationError.NoSpeech)
            finishing -> AfterStop.End(text, null)
            else -> AfterStop.Listen
        }
        else -> AfterStop.End(text, kind)
    }
}

/**
 * The ways the OS source listens, best first. When one lacks the language before a word is heard it tries the next:
 * on the device (Android 12+), then the default service asked to prefer offline, then the default service as it likes
 * (online when it has no offline pack).
 */
internal enum class Listening { OnDevice, PreferOffline, Online }

private fun join(a: String, b: String) = listOf(a.trim(), b.trim()).filter { it.isNotEmpty() }.joinToString(" ")

/**
 * Dictation with the phone's own speech recognizer ([SpeechRecognizer]): on the device when it can
 * (`createOnDeviceSpeechRecognizer`, Android 12+), else the default recognition service, asked to prefer offline,
 * and online when it has no offline pack for the language ([Listening]). It streams partial text and the microphone's level, and listens again after each sentence until [finish]. Neither the
 * audio nor the text is logged. Every call and callback runs on the main thread.
 */
class OsDictationSource(context: Context) : DictationSource {
    private val context = context.applicationContext
    private val main = Handler(Looper.getMainLooper())
    private var recognizer: SpeechRecognizer? = null
    private var onEvent: ((DictationEvent) -> Unit)? = null
    private var listening = Listening.OnDevice
    /** The text of the sentences already finished in this session. */
    private var done = ""
    /** The current sentence so far. */
    private var current = ""
    private var finishing = false
    private var relisten: Runnable? = null

    override fun start(onEvent: (DictationEvent) -> Unit) {
        close()
        this.onEvent = onEvent
        done = ""
        current = ""
        finishing = false
        val device = Build.VERSION.SDK_INT >= 31 && SpeechRecognizer.isOnDeviceRecognitionAvailable(context)
        if (!device && !SpeechRecognizer.isRecognitionAvailable(context)) {
            stop(AfterStop.End(null, DictationError.Unavailable))
            return
        }
        open(if (device) Listening.OnDevice else Listening.PreferOffline)
    }

    override fun finish() {
        if (onEvent == null || finishing) return
        finishing = true
        if (relisten != null) {
            // Between sentences: nothing more is coming.
            main.removeCallbacks(relisten!!)
            relisten = null
            stopped(null)
        } else {
            recognizer?.stopListening()
        }
    }

    override fun cancel() {
        val listener = onEvent ?: return
        close()
        listener(DictationEvent.Ended)
    }

    private fun open(way: Listening) {
        recognizer?.destroy()
        listening = way
        val created = try {
            if (way == Listening.OnDevice && Build.VERSION.SDK_INT >= 31) SpeechRecognizer.createOnDeviceSpeechRecognizer(context)
            else SpeechRecognizer.createSpeechRecognizer(context)
        } catch (_: RuntimeException) {
            null
        }
        if (created == null) {
            stop(AfterStop.End(null, DictationError.Unavailable))
            return
        }
        created.setRecognitionListener(listener)
        recognizer = created
        listen()
    }

    private fun listen() {
        val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
            .putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, listening != Listening.Online)
            .putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 1)
            .putExtra(RecognizerIntent.EXTRA_CALLING_PACKAGE, context.packageName)
        recognizer?.startListening(intent)
    }

    private fun stopped(error: Int?) {
        if (onEvent == null) return
        val heard = join(done, current)
        when (val next = afterStop(heard, error, finishing, canFallBack = listening != Listening.Online)) {
            AfterStop.Listen -> {
                done = heard
                current = ""
                // Not from inside the recognizer's own callback.
                val again = Runnable {
                    relisten = null
                    listen()
                }
                relisten = again
                main.post(again)
            }
            AfterStop.FallBack -> {
                val next = Listening.entries[listening.ordinal + 1]
                // Outside the recognizer's callback. The default service is the same for both of its ways, so it
                // keeps its connection and only listens again.
                val again = Runnable {
                    relisten = null
                    if (listening == Listening.OnDevice) {
                        open(next)
                    } else {
                        listening = next
                        listen()
                    }
                }
                relisten = again
                main.post(again)
            }
            is AfterStop.End -> stop(next)
        }
    }

    private fun stop(end: AfterStop.End) {
        val listener = onEvent ?: return
        close()
        end.text?.let { listener(DictationEvent.Final(it)) }
        end.error?.let { listener(DictationEvent.Failed(it)) }
        listener(DictationEvent.Ended)
    }

    private fun close() {
        relisten?.let(main::removeCallbacks)
        relisten = null
        recognizer?.let {
            it.cancel()
            it.destroy()
        }
        recognizer = null
        onEvent = null
    }

    private fun firstResult(bundle: Bundle?): String =
        bundle?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull().orEmpty()

    private val listener = object : RecognitionListener {
        override fun onReadyForSpeech(params: Bundle?) = Unit
        override fun onBeginningOfSpeech() = Unit
        override fun onBufferReceived(buffer: ByteArray?) = Unit
        override fun onEndOfSpeech() = Unit
        override fun onEvent(eventType: Int, params: Bundle?) = Unit

        override fun onRmsChanged(rmsdB: Float) {
            // Recognizers report about -2 dB in silence and 10 dB for a loud voice.
            onEvent?.invoke(DictationEvent.Level(((rmsdB + 2f) / 12f).coerceIn(0f, 1f)))
        }

        override fun onPartialResults(partialResults: Bundle?) {
            val text = firstResult(partialResults)
            if (text.isEmpty()) return
            current = text
            onEvent?.invoke(DictationEvent.Partial(join(done, current)))
        }

        override fun onResults(results: Bundle?) {
            firstResult(results).takeIf { it.isNotBlank() }?.let { current = it }
            onEvent?.invoke(DictationEvent.Partial(join(done, current)))
            stopped(null)
        }

        override fun onError(error: Int) = stopped(error)
    }
}
