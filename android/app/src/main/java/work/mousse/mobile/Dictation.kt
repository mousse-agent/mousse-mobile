package work.mousse.mobile

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.SystemClock
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/** Why dictation stopped early. Fixed kinds, so every source reports the same few (AGENTS.md rule 4). */
enum class DictationError { PermissionDenied, Unavailable, NoSpeech, Network, Busy, Failed }

/**
 * What a [DictationSource] reports, always on the main thread. After `start` a source sends any number of [Partial]
 * and [Level], then at most one [Final] (the words heard, never lost to an error) and at most one [Failed], then
 * [Ended] exactly once. After `cancel` it sends only [Ended].
 */
sealed interface DictationEvent {
    /** Everything heard so far in this session; it may still change. */
    data class Partial(val text: String) : DictationEvent
    /** The text to keep. */
    data class Final(val text: String) : DictationEvent
    /** The microphone's loudness from 0 to 1. */
    data class Level(val level: Float) : DictationEvent
    data class Failed(val error: DictationError) : DictationEvent
    data object Ended : DictationEvent
}

/**
 * Something that turns speech into text for the composer: today the phone's own recognizer ([OsDictationSource]).
 * A later source (a paired computer's speech model, docs/phone-controls.md) implements the same three calls and
 * events, so the state holder and the composer stay as they are.
 */
interface DictationSource {
    /** Android permissions to hold before [start]; the state holder asks for them the first time. */
    val permissions: List<String> get() = listOf(Manifest.permission.RECORD_AUDIO)
    /** Starts listening. Events go to [onEvent] until [DictationEvent.Ended]. */
    fun start(onEvent: (DictationEvent) -> Unit)
    /** Stops listening and delivers the final text. */
    fun finish()
    /** Stops listening and drops what was heard. */
    fun cancel()
}

/** Makes the dictation source for a composer. The debug demo provides a fake one. */
val LocalDictationSource = staticCompositionLocalOf<(Context) -> DictationSource> { { OsDictationSource(it) } }

/** The bars the wave shows: about 2.4 s at [LEVEL_TICK_MS] each. */
const val DICTATION_LEVELS = 24
private const val LEVEL_TICK_MS = 100L
/** How long Done waits for the source's final text before keeping the last partial text instead. */
private const val FINISH_WAIT_MS = 4_000L

/** A short plain line for the person, or null for no message. */
fun dictationMessage(error: DictationError, inSettings: Boolean = false): String = when (error) {
    DictationError.PermissionDenied ->
        if (inSettings) "Microphone access is off. Turn it on in Settings › Apps › Mousse › Permissions."
        else "Mousse needs the microphone to dictate."
    DictationError.Unavailable -> "Dictation isn’t available on this phone. You can still type."
    DictationError.NoSpeech -> "Didn’t catch anything. Try again."
    DictationError.Network -> "Couldn’t reach speech recognition. Check the connection and try again."
    DictationError.Busy -> "Speech recognition is busy. Try again in a moment."
    DictationError.Failed -> "Dictation stopped. Try again."
}

/**
 * A composer's dictation: idle or listening, the text heard so far ([partial]), the seconds listened, the last
 * [DICTATION_LEVELS] loudness values for a wave (oldest first) and a short plain [message] when it couldn't listen.
 * The final text goes to the composer through `onText`; typed text is never touched.
 */
@Stable
class DictationState internal constructor(
    private val source: DictationSource,
    private val scope: CoroutineScope,
    private val onText: () -> (String) -> Unit,
) {
    var listening by mutableStateOf(false)
        private set
    /** Done was tapped and the final text is on its way. */
    var finishing by mutableStateOf(false)
        private set
    var partial by mutableStateOf("")
        private set
    var seconds by mutableIntStateOf(0)
        private set
    var levels by mutableStateOf(silence)
        private set
    var message by mutableStateOf<String?>(null)
        private set
    /** The microphone permission is off for good; [openSettings] takes the person there. */
    var settingsNeeded by mutableStateOf(false)
        private set

    internal var requestPermissions: ((Array<String>) -> Unit)? = null
    internal var context: Context? = null
    private var session = 0
    private var peak = 0f
    private var ticker: Job? = null
    private var finishTimer: Job? = null

    /** Starts listening, first asking for the microphone if this source needs it and the app doesn't hold it. */
    fun start() {
        if (listening) return
        message = null
        settingsNeeded = false
        val context = context ?: return
        val missing = source.permissions.filter {
            context.checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED
        }
        val ask = requestPermissions
        if (missing.isEmpty()) begin()
        else if (ask != null) ask(missing.toTypedArray())
        else fail(DictationError.PermissionDenied)
    }

    /** Stops listening and keeps the text. */
    fun finish() {
        if (!listening || finishing) return
        finishing = true
        source.finish()
        val mine = session
        finishTimer = scope.launch {
            delay(FINISH_WAIT_MS)
            // The source never answered: keep what it showed last.
            if (mine == session && listening) {
                val text = partial
                end()
                source.cancel()
                if (text.isNotBlank()) onText()(text)
            }
        }
    }

    /** Stops listening and drops what was heard. */
    fun cancel() {
        if (!listening) return
        end()
        source.cancel()
    }

    fun dismissMessage() {
        message = null
        settingsNeeded = false
    }

    /** Opens this app's page in the system settings, where the microphone can be allowed. */
    fun openSettings() {
        val context = context ?: return
        context.startActivity(
            Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
    }

    internal fun permissionResult(granted: Map<String, Boolean>) {
        if (granted.isNotEmpty() && granted.values.all { it }) {
            begin()
            return
        }
        // After a denial the system stops asking once it would no longer explain why: that is "off for good".
        val activity = context?.findActivity()
        val forGood = activity != null && granted.filterValues { !it }.keys.any { !activity.shouldShowRequestPermissionRationale(it) }
        fail(DictationError.PermissionDenied, inSettings = forGood)
    }

    private fun begin() {
        val mine = ++session
        listening = true
        finishing = false
        partial = ""
        seconds = 0
        levels = silence
        peak = 0f
        val started = SystemClock.elapsedRealtime()
        ticker = scope.launch {
            while (isActive) {
                delay(LEVEL_TICK_MS)
                levels = levels.drop(1) + peak
                // Halve rather than drop, so a source that reports less often than a tick still draws a wave.
                peak *= 0.5f
                val now = ((SystemClock.elapsedRealtime() - started) / 1000).toInt()
                if (now != seconds) seconds = now
            }
        }
        source.start { event -> if (mine == session) handle(event) }
    }

    private fun handle(event: DictationEvent) {
        when (event) {
            is DictationEvent.Partial -> partial = event.text
            is DictationEvent.Level -> peak = maxOf(peak, event.level.coerceIn(0f, 1f))
            is DictationEvent.Final -> if (event.text.isNotBlank()) onText()(event.text.trim())
            is DictationEvent.Failed -> fail(event.error)
            DictationEvent.Ended -> end()
        }
    }

    private fun fail(error: DictationError, inSettings: Boolean = false) {
        message = dictationMessage(error, inSettings)
        settingsNeeded = inSettings
    }

    private fun end() {
        session++
        ticker?.cancel()
        finishTimer?.cancel()
        listening = false
        finishing = false
        partial = ""
        levels = silence
    }

    internal fun dispose() {
        if (listening) {
            end()
            source.cancel()
        }
    }

    private companion object {
        val silence = List(DICTATION_LEVELS) { 0f }
    }
}

/**
 * The dictation state for one composer, listening through [source]. [onText] gets the final text to put in the field.
 * It stops (keeping the text) when the app goes to the background, and drops a session still running when it leaves.
 */
@Composable
fun rememberDictation(source: DictationSource, onText: (String) -> Unit): DictationState {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val latest = rememberUpdatedState(onText)
    val state = remember(source) { DictationState(source, scope) { latest.value } }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        state.permissionResult(it)
    }
    state.context = context
    state.requestPermissions = { launcher.launch(it) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(state, lifecycle) {
        val observer = LifecycleEventObserver { _, event -> if (event == Lifecycle.Event.ON_STOP) state.finish() }
        lifecycle.addObserver(observer)
        onDispose {
            lifecycle.removeObserver(observer)
            state.dispose()
        }
    }
    return state
}

/** [rememberDictation] with the source [LocalDictationSource] makes: the phone's recognizer, or the demo's fake. */
@Composable
fun rememberDictation(onText: (String) -> Unit): DictationState {
    val make = LocalDictationSource.current
    val context = LocalContext.current
    val source = remember(make) { make(context) }
    return rememberDictation(source, onText)
}

/** [ListeningBar] for a dictation; it reads the state in its own scope, so the composer doesn't redraw with the wave. */
@Composable
fun DictationListeningBar(dictation: DictationState, modifier: Modifier = Modifier) {
    ListeningBar(
        dictation.seconds, dictation.levels, dictation::cancel, dictation::finish, modifier,
        finishing = dictation.finishing,
    )
}

private tailrec fun Context.findActivity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.findActivity()
    else -> null
}
