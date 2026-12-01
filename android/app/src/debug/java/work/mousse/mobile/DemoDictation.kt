package work.mousse.mobile

import android.os.Handler
import android.os.Looper
import kotlin.math.abs
import kotlin.math.sin

/**
 * Debug demo: dictation with no microphone or recognizer. It "hears" [sentence] a word at a time with a moving level,
 * then stays quiet until Done (the words so far) or Cancel (nothing), like the phone's recognizer between sentences.
 */
internal class DemoDictationSource(private val sentence: String = "Can you check the release notes") : DictationSource {
    override val permissions: List<String> = emptyList()
    private val main = Handler(Looper.getMainLooper())
    private val words = sentence.split(' ')
    private var onEvent: ((DictationEvent) -> Unit)? = null
    private var tick = 0
    private var heard = 0

    private val step = object : Runnable {
        override fun run() {
            val emit = onEvent ?: return
            tick++
            val speaking = heard < words.size
            val level = if (speaking) 0.35f + 0.55f * abs(sin(tick * 0.9f)) else 0.04f
            emit(DictationEvent.Level(level))
            if (speaking && tick % TICKS_PER_WORD == 0) {
                heard++
                emit(DictationEvent.Partial(text()))
            }
            main.postDelayed(this, TICK_MS)
        }
    }

    private fun text() = words.take(heard).joinToString(" ")

    override fun start(onEvent: (DictationEvent) -> Unit) {
        stop()
        this.onEvent = onEvent
        tick = 0
        heard = 0
        main.postDelayed(step, TICK_MS)
    }

    override fun finish() {
        val emit = onEvent ?: return
        val text = text()
        stop()
        if (text.isEmpty()) emit(DictationEvent.Failed(DictationError.NoSpeech)) else emit(DictationEvent.Final(text))
        emit(DictationEvent.Ended)
    }

    override fun cancel() {
        val emit = onEvent ?: return
        stop()
        emit(DictationEvent.Ended)
    }

    private fun stop() {
        main.removeCallbacks(step)
        onEvent = null
    }

    private companion object {
        const val TICK_MS = 90L
        const val TICKS_PER_WORD = 4
    }
}
