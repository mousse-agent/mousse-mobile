package work.mousse.mobile

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import kotlin.math.exp
import androidx.compose.runtime.withFrameNanos
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

/** 0:07, 1:23, 12:05: minutes and seconds listened, as desktop's recorder shows them. */
fun listeningTime(seconds: Int): String {
    val whole = seconds.coerceAtLeast(0)
    return "${whole / 60}:${(whole % 60).toString().padStart(2, '0')}"
}

/** The same time for a screen reader: "7 seconds", "1 minute 23 seconds". */
private fun spokenTime(seconds: Int): String {
    val whole = seconds.coerceAtLeast(0)
    val minutes = whole / 60
    val rest = whole % 60
    val secondsText = if (rest == 1) "1 second" else "$rest seconds"
    return when {
        minutes == 0 -> secondsText
        rest == 0 -> if (minutes == 1) "1 minute" else "$minutes minutes"
        else -> (if (minutes == 1) "1 minute " else "$minutes minutes ") + secondsText
    }
}

/**
 * The microphone's loudness for the listening wave. The recognizer's callback [report]s levels from 0 to 1 whenever it
 * has one (Android about every 50 ms, iOS per audio buffer); the wave calls [advance] once per display frame and reads
 * [level] and [bar]. It is not Compose state, so a report never recomposes anything: only the wave's drawing reads it.
 *
 * Each frame the shown level follows the reports with a fast attack and a slower decay, and a report counts as a peak
 * that fades on its own, so a recognizer that goes quiet between sentences lets the wave settle. Every [slotMs] the
 * loudest level of that slot becomes a bar; bars scroll left continuously between slots, so the wave moves at the
 * display's own rate (60 or 120 fps) rather than in steps.
 */
class LevelMeter(val bars: Int = WAVE_BARS, private val slotMs: Int = WAVE_SLOT_MS) {
    private val history = FloatArray(bars)
    private var newest = 0
    private var target = 0f
    private var shown = 0f
    private var slotPeak = 0f
    private var slotStart = 0L
    private var lastFrame = 0L
    private var frozen = false

    /** The shown level now, smoothed. */
    val level: Float get() = shown

    /** A new level from the microphone, 0 to 1. */
    fun report(level: Float) {
        if (!frozen) target = maxOf(target, level.coerceIn(0f, 1f))
    }

    /** Back to silence, for a new session. */
    fun reset() {
        history.fill(0f)
        target = 0f
        shown = 0f
        slotPeak = 0f
        lastFrame = 0L
        frozen = false
    }

    /** Moves the wave to the frame at [frameNanos]. Returns how far into the current slot it is, from 0 to 1. */
    fun advance(frameNanos: Long): Float {
        if (frozen) return 0f
        if (lastFrame == 0L || frameNanos - lastFrame > 500_000_000L) {
            // The first frame, or back after a long pause (off screen): start the clock again, without a burst of bars.
            lastFrame = frameNanos
            slotStart = frameNanos
        }
        val seconds = (frameNanos - lastFrame).coerceAtLeast(0L) / 1e9f
        lastFrame = frameNanos
        val rate = if (target > shown) ATTACK_S else DECAY_S
        shown += (target - shown) * (1f - exp(-seconds / rate))
        // A report is a peak that fades from when it came, so this frame still sees it whole.
        target *= exp(-seconds / PEAK_FADE_S)
        slotPeak = maxOf(slotPeak, shown)
        val slot = slotMs * 1_000_000L
        while (frameNanos - slotStart >= slot) {
            newest = (newest + 1) % bars
            history[newest] = slotPeak
            slotPeak = shown
            slotStart += slot
        }
        return ((frameNanos - slotStart).toFloat() / slot).coerceIn(0f, 1f)
    }

    /** A finished bar: 0 is the newest, [bars] - 1 the oldest. */
    fun bar(age: Int): Float = history[((newest - age) % bars + bars) % bars]

    companion object {
        private const val ATTACK_S = 0.045f
        private const val DECAY_S = 0.16f
        private const val PEAK_FADE_S = 0.22f

        /** A still meter showing [levels] (oldest first), for the gallery and pictures. */
        fun preview(levels: List<Float>): LevelMeter = LevelMeter(levels.size.coerceAtLeast(1)).apply {
            levels.forEachIndexed { index, value -> history[index] = value.coerceIn(0f, 1f) }
            newest = levels.size - 1
            shown = levels.lastOrNull() ?: 0f
            frozen = true
        }
    }
}

/** The bars across the wave: about 2.5 s at [WAVE_SLOT_MS] each. */
const val WAVE_BARS = 36
const val WAVE_SLOT_MS = 70

/**
 * The composer's row while dictating, as desktop's recorder: a still red dot, the time listened, the microphone's
 * level as a wave across the width, then Cancel (drops what was heard). Done is the round button beside the composer;
 * pass [onDone] to show it here too, as desktop's recorder does. [seconds] is the time listened so far. With motion held
 * still the bars keep one shape and only rise and fall with the voice. Done waits while [finishing].
 */
@Composable
fun ListeningBar(
    seconds: Int,
    meter: LevelMeter,
    onCancel: () -> Unit,
    modifier: Modifier = Modifier,
    onDone: (() -> Unit)? = null,
    finishing: Boolean = false,
) {
    val c = Mousse.colors
    Row(modifier.fillMaxWidth().heightIn(min = MousseTokens.touch), verticalAlignment = Alignment.CenterVertically) {
        Row(
            Modifier.weight(1f).semantics(mergeDescendants = true) {
                contentDescription = "Listening, ${spokenTime(seconds)}"
            },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Spacer(Modifier.width(MousseTokens.space3))
            // Desktop's dot: still, with a soft ring. The wave already shows the microphone is live.
            Box(
                Modifier.size(13.dp).drawBehind {
                    drawCircle(c.danger.fade(0.18f), radius = 6.5.dp.toPx())
                    drawCircle(c.danger, radius = 3.5.dp.toPx())
                },
            )
            Spacer(Modifier.width(10.dp))
            Text(
                listeningTime(seconds),
                style = Mousse.type.subhead.copy(fontFeatureSettings = "tnum"),
                color = c.text,
                maxLines = 1,
                modifier = Modifier.widthIn(min = 34.dp),
            )
            Spacer(Modifier.width(10.dp))
            LevelWave(meter, c.textSecondary, Modifier.weight(1f).height(24.dp))
            Spacer(Modifier.width(MousseTokens.space2))
        }
        IconButton(MousseIcons.close, "Cancel dictation", onCancel, iconSize = 18.dp)
        if (onDone != null) {
            Box(
                Modifier.size(MousseTokens.touch)
                    .clip(CircleShape)
                    .clickable(enabled = !finishing, role = Role.Button, onClickLabel = "Done", onClick = onDone)
                    .semantics { contentDescription = "Done" },
                contentAlignment = Alignment.Center,
            ) {
                // Desktop's Done: the text colour filled, the check in the surface colour.
                Box(
                    Modifier.size(MousseTokens.sendButton).clip(CircleShape)
                        .background(if (finishing) c.text.fade(0.12f) else c.text),
                    contentAlignment = Alignment.Center,
                ) {
                    if (finishing) Spinner(16.dp, c.textSecondary)
                    else Icon(MousseIcons.check, c.raised, size = 18.dp, weight = 2.4f)
                }
            }
        }
    }
}

/** Height of a bar at silence, as a share of the full height (desktop's REST). */
private const val REST = 0.12f

/** The still wave's shape: a hump with some ripple, so it reads as sound rather than a bar chart (desktop's). */
private fun stillShape(index: Int, bars: Int): Float {
    val hump = sin(PI * (index + 0.5) / bars)
    val ripple = 0.75 + 0.25 * sin(index * 1.7) * cos(index * 0.6)
    return (hump * ripple).toFloat()
}

/**
 * The level wave: one rounded bar per slot, newest on the right, scrolling left smoothly and fading out on the left.
 * A frame loop moves the [meter] and bumps one value that only the drawing reads, so it redraws every display frame
 * without recomposing or measuring anything. With motion held still the bars stay in one shape scaled by the level.
 */
@Composable
fun LevelWave(meter: LevelMeter, color: Color, modifier: Modifier) {
    val still = Mousse.still
    val frame = remember(meter) { mutableLongStateOf(0L) }
    val slot = remember(meter) { mutableFloatStateOf(0f) }
    LaunchedEffect(meter) {
        while (true) {
            withFrameNanos { now ->
                slot.floatValue = meter.advance(now)
                frame.longValue = now
            }
        }
    }
    Canvas(modifier) {
        frame.longValue // Redraw on every frame.
        val bars = meter.bars
        val pitch = size.width / bars
        val width = minOf(3.dp.toPx(), pitch * 0.6f)
        if (still) {
            val loud = meter.level
            for (index in 0 until bars) {
                val height = size.height * (REST + (1 - REST) * (loud * stillShape(index, bars)).coerceIn(0f, 1f))
                drawRoundRect(color, Offset(index * pitch + (pitch - width) / 2, (size.height - height) / 2),
                    Size(width, height), CornerRadius(width / 2))
            }
            return@Canvas
        }
        val into = slot.floatValue
        // The bar still filling enters from the right edge as its slot passes; the finished ones move left with it.
        for (age in -1 until bars) {
            val value = if (age < 0) meter.level else meter.bar(age)
            val center = size.width - pitch * (age + 1 + into) + pitch / 2
            if (center < -pitch || center > size.width + pitch / 2) continue
            val height = size.height * (REST + (1 - REST) * value.coerceIn(0f, 1f))
            // The left fifth fades in, as desktop's mask does, so old bars leave quietly.
            val fade = (center / (size.width * 0.2f)).coerceIn(0f, 1f)
            drawRoundRect(
                color.fade(fade),
                Offset(center - width / 2, (size.height - height) / 2),
                Size(width, height),
                CornerRadius(width / 2),
            )
        }
    }
}
/**
 * The composer's microphone: a 48dp target with the mic icon. While [listening] it shows the accent, with a soft ring
 * that breathes unless motion is held still. Its spoken label is always "Dictate"; listening is said as its state.
 */
@Composable
fun MicButton(
    listening: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    val c = Mousse.colors
    val still = Mousse.still
    val breathing = listening && !still
    val ring = if (breathing) {
        val transition = rememberInfiniteTransition(label = "mic")
        transition.animateFloat(
            0f, 1f, infiniteRepeatable(tween(1100, easing = LinearEasing), RepeatMode.Reverse), label = "ring",
        )
    } else null
    Box(
        modifier.size(MousseTokens.touch)
            .clip(CircleShape)
            .clickable(enabled = enabled, role = Role.Button, onClickLabel = "Dictate", onClick = onClick)
            .semantics {
                contentDescription = "Dictate"
                selected = listening
                if (listening) stateDescription = "Listening"
            },
        contentAlignment = Alignment.Center,
    ) {
        if (listening) {
            Box(
                Modifier.size(MousseTokens.sendButton).drawBehind {
                    val base = size.minDimension / 2
                    // Read in the draw phase only, so the breathing never recomposes.
                    val grow = ring?.value ?: 0f
                    drawCircle(c.accent.fade(0.16f * (1f - grow)), radius = base + 5.dp.toPx() * grow)
                    drawCircle(c.accentTint, radius = base)
                },
            )
        }
        Icon(
            MousseIcons.mic,
            when {
                !enabled -> c.textSecondary.fade(0.4f)
                listening -> c.accentText
                else -> c.textSecondary
            },
            size = if (listening) 20.dp else 22.dp,
        )
    }
}
