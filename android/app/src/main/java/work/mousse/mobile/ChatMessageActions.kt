package work.mousse.mobile

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import androidx.activity.compose.BackHandler
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlinx.coroutines.launch
import androidx.compose.runtime.staticCompositionLocalOf
import uniffi.mousse_mobile_core.copiedText
import uniffi.mousse_mobile_core.quoteLine
import uniffi.mousse_mobile_core.replyQuoteOf
import uniffi.mousse_mobile_core.spokenText

/**
 * What a reply answers while it is being written. [messageId] goes as a bot message's `replyTo`; [quote] goes into the
 * text as a Markdown quote (a thread reply, or words picked with Select text), as desktop sends both.
 */
internal data class ReplyDraft(val title: String, val snippet: String, val messageId: String? = null, val quote: String? = null)

/** A message the actions work on: its id, its words and who wrote it. */
internal class ActionMessage(
    val id: String,
    val text: String,
    /** The words of a message the phone shortened, read from its computer. */
    val fullText: (suspend () -> String?)? = null,
)

/**
 * The selection of a chat's messages (long press, then taps), and the one message whose words are open for picking
 * with Select text. Kept in the transcript's order.
 */
internal class MessageSelection {
    val ids = mutableStateListOf<String>()
    var textOf by mutableStateOf<String?>(null)
    val active get() = ids.isNotEmpty()

    fun toggle(id: String) {
        if (id in ids) ids.remove(id) else ids.add(id)
    }

    fun clear() {
        ids.clear()
    }
}

@Composable
internal fun rememberMessageSelection(key: Any): MessageSelection {
    val selection = remember(key) { MessageSelection() }
    BackHandler(selection.active) { selection.clear() }
    BackHandler(selection.textOf != null && !selection.active) { selection.textOf = null }
    return selection
}

/** The words of [messages] (oldest first), the full text of any the phone shortened. */
internal suspend fun wordsOf(messages: List<ActionMessage>): String =
    copiedText(messages.map { message -> message.fullText?.invoke() ?: message.text })

internal fun copyToClipboard(context: Context, text: String) {
    val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
    clipboard.setPrimaryClip(ClipData.newPlainText("Message", text))
}

/** The system share sheet with [text]. */
internal fun shareText(context: Context, text: String) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
    context.startActivity(Intent.createChooser(send, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
}

/** A thread reply to a whole message: its words as the quote. */
internal fun threadReply(title: String, text: String): ReplyDraft {
    val quote = replyQuoteOf(text)
    return ReplyDraft(title, quote.lineSequence().firstOrNull { it.isNotBlank() }.orEmpty(), quote = quote)
}

/** A reply that quotes words picked with Select text. */
internal fun quoteReply(title: String, picked: String): ReplyDraft {
    val quote = picked.trim()
    return ReplyDraft(title, quote.lineSequence().firstOrNull { it.isNotBlank() }.orEmpty(), quote = quote)
}

/**
 * Debug demo mode only: the message action a chat opens with, on its newest messages: `select` (one), `select2` (two),
 * `reply`, `quote` (a reply quoting picked words), `text` (Select text), `speak` (the Read aloud bar, without a voice) or
 * `react` (the newest message that takes a reaction, selected, with its quick reactions).
 */
internal val LocalMessageActionsStart = staticCompositionLocalOf<String?> { null }

/** Puts a chat in the demo's starting [state] once its messages are in; [newest] are the actionable ones, newest first. */
@Composable
internal fun DemoMessageActions(
    state: String?,
    newest: List<ActionMessage>,
    selection: MessageSelection,
    voice: ReadAloud,
    reactable: ActionMessage? = null,
    reply: (ActionMessage, String?) -> Unit,
) {
    val first = newest.firstOrNull()
    androidx.compose.runtime.LaunchedEffect(state, first?.id) {
        if (state == null || first == null) return@LaunchedEffect
        when (state) {
            "select" -> selection.ids.add(first.id)
            "select2" -> newest.take(2).reversed().forEach { selection.ids.add(it.id) }
            "reply" -> reply(first, null)
            "quote" -> reply(first, first.text.lineSequence().firstOrNull { it.isNotBlank() }?.take(80))
            "text" -> selection.textOf = first.id
            "speak" -> voice.pretend(first.id, quoteLine(first.text))
            "react" -> selection.ids.add((reactable ?: first).id)
        }
    }
}

/** What the phone's voice is reading: which message, and whether it is paused. */
internal data class Speaking(val id: String, val title: String, val paused: Boolean)

/**
 * Read aloud with the phone's own voice (TextToSpeech), never Mousse's: one message at a time, a paragraph per
 * utterance so Pause can resume at the paragraph it stopped in. A new message stops the one before. In the background
 * it reads on for a short while, then stops.
 */
internal class ReadAloud(context: Context) {
    var speaking by mutableStateOf<Speaking?>(null)
        private set
    private val main = Handler(Looper.getMainLooper())
    private var ready = false
    /** The voice finished starting, well or not: a failed start fails every later [speak] at once. */
    private var started = false
    private var paragraphs: List<String> = emptyList()
    private var next = 0
    private var waiting: (() -> Unit)? = null
    private var unavailable: (() -> Unit)? = null
    private val voice: TextToSpeech = TextToSpeech(context.applicationContext) { status ->
        main.post {
            ready = status == TextToSpeech.SUCCESS
            started = true
            if (ready) waiting?.invoke() else unavailable?.invoke()
            waiting = null
            unavailable = null
        }
    }

    init {
        voice.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
            override fun onStart(utteranceId: String) {
                main.post { next = utteranceId.substringAfterLast('#').toIntOrNull()?.plus(1) ?: next }
            }

            override fun onDone(utteranceId: String) {
                main.post {
                    val current = speaking ?: return@post
                    if (!current.paused && utteranceId == "${current.id}#${paragraphs.lastIndex}") speaking = null
                }
            }

            @Deprecated("Deprecated in Java")
            override fun onError(utteranceId: String) {
                main.post { speaking = null }
            }
        })
    }

    /** Reads [text] (Markdown) aloud; [failed] says why when the phone has no voice. */
    fun speak(id: String, title: String, text: String, failed: () -> Unit) {
        voice.stop()
        paragraphs = spokenText(text).split("\n\n").filter { it.isNotBlank() }
        next = 0
        if (paragraphs.isEmpty()) {
            speaking = null
            return
        }
        if (started && !ready) {
            speaking = null
            failed()
            return
        }
        speaking = Speaking(id, title, paused = false)
        val start = { queueFrom(0) }
        if (ready) start() else {
            waiting = start
            unavailable = {
                speaking = null
                failed()
            }
        }
    }

    private fun queueFrom(index: Int) {
        val id = speaking?.id ?: return
        for (at in index..paragraphs.lastIndex) {
            voice.speak(paragraphs[at], if (at == index) TextToSpeech.QUEUE_FLUSH else TextToSpeech.QUEUE_ADD, null, "$id#$at")
        }
    }

    /** Debug demo mode only: shows the bar for [id] without a voice. */
    fun pretend(id: String, title: String) {
        speaking = Speaking(id, title, paused = false)
    }

    fun pauseOrResume() {
        val current = speaking ?: return
        if (current.paused) {
            speaking = current.copy(paused = false)
            queueFrom((next - 1).coerceAtLeast(0))
        } else {
            speaking = current.copy(paused = true)
            voice.stop()
        }
    }

    fun stop() {
        voice.stop()
        speaking = null
    }

    fun close() {
        main.removeCallbacksAndMessages(null)
        voice.stop()
        voice.shutdown()
    }

    /** Leaving the app lets the voice finish its sentence and a little more, then stops it. */
    fun backgrounded(gone: Boolean) {
        main.removeCallbacks(stopper)
        if (gone && speaking != null) main.postDelayed(stopper, BACKGROUND_MS)
    }

    private val stopper = Runnable { stop() }

    private companion object {
        const val BACKGROUND_MS = 30_000L
    }
}

/** The screen's Read aloud: the voice lives as long as the chat is open. */
@Composable
internal fun rememberReadAloud(): ReadAloud {
    val context = LocalContext.current
    val voice = remember { ReadAloud(context) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(voice, lifecycle) {
        val watch = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_STOP -> voice.backgrounded(true)
                Lifecycle.Event.ON_START -> voice.backgrounded(false)
                else -> Unit
            }
        }
        lifecycle.addObserver(watch)
        onDispose {
            lifecycle.removeObserver(watch)
            voice.close()
        }
    }
    return voice
}

/**
 * The chat's top bar while messages are selected: close and how many, then Reply (one message), Copy, Read aloud (one)
 * and Share, with Select text and [more] in the menu. While one message's words are open for picking it reads
 * "Select text" with Done.
 */
@Composable
internal fun MessageSelectionBar(
    selection: MessageSelection,
    picked: List<ActionMessage>,
    voice: ReadAloud,
    titleOf: (ActionMessage) -> String,
    reply: ((ActionMessage) -> Unit)?,
    more: List<BarAction> = emptyList(),
) {
    val context = LocalContext.current
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val tint = Mousse.colors.text
    if (!selection.active) {
        SelectionBar(0, { selection.textOf = null }, title = "Select text", closeLabel = "Done") {}
        return
    }
    val one = picked.singleOrNull()
    fun done() = selection.clear()
    val overflow = buildList {
        if (one != null) add(BarAction(MousseIcons.textSelect, "Select text") {
            selection.textOf = one.id
            done()
        })
        addAll(more)
    }
    // Copy, Read aloud and Share end the selection once their words are in: ending it first would take this bar, and
    // the scope reading a shortened row's full text, away before the text arrives.
    SelectionBar(selection.ids.size, ::done, overflow = overflow) {
        if (one != null && reply != null) IconButton(MousseIcons.reply, "Reply", {
            reply(one)
            done()
        }, tint = tint)
        IconButton(MousseIcons.copy, "Copy", {
            scope.launch {
                try {
                    copyToClipboard(context, wordsOf(picked))
                    // Android 13 and later show their own note for a copy.
                    if (android.os.Build.VERSION.SDK_INT < 33) {
                        android.widget.Toast.makeText(context, if (picked.size == 1) "Message copied" else "Messages copied", android.widget.Toast.LENGTH_SHORT).show()
                    }
                } finally {
                    done()
                }
            }
        }, tint = tint, enabled = picked.isNotEmpty())
        if (one != null) IconButton(MousseIcons.speaker, "Read aloud", {
            scope.launch {
                try {
                    val words = one.fullText?.invoke() ?: one.text
                    voice.speak(one.id, titleOf(one), words) {
                        android.widget.Toast.makeText(context, "This phone has no voice to read with.", android.widget.Toast.LENGTH_SHORT).show()
                    }
                } finally {
                    done()
                }
            }
        }, tint = tint)
        IconButton(MousseIcons.share, "Share", {
            scope.launch {
                try {
                    shareText(context, wordsOf(picked))
                } finally {
                    done()
                }
            }
        }, tint = tint, enabled = picked.isNotEmpty())
    }
}

/** The bar over the composer while the phone's voice reads a message. */
@Composable
internal fun ReadAloudBar(voice: ReadAloud) {
    val speaking = voice.speaking ?: return
    androidx.compose.foundation.layout.Column {
        Hairline()
        SpeechBar(speaking.title, !speaking.paused, voice::pauseOrResume, voice::stop)
    }
}
