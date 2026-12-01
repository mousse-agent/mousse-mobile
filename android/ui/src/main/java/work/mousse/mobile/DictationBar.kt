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
 * The composer's row while dictating, as desktop's recorder: a still red dot, the time listened, the microphone's
 * level as a wave across the width, then Cancel (drops what was heard) and Done (keeps it). [levels] are recent
 * loudness values from 0 to 1, oldest first, one bar each; [seconds] is the time listened so far. With motion held
 * still the bars keep one shape and only rise and fall with the voice. Done waits while [finishing].
 */
@Composable
fun ListeningBar(
    seconds: Int,
    levels: List<Float>,
    onCancel: () -> Unit,
    onDone: () -> Unit,
    modifier: Modifier = Modifier,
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
            LevelWave(levels, c.textSecondary, Modifier.weight(1f).height(24.dp))
            Spacer(Modifier.width(MousseTokens.space2))
        }
        IconButton(MousseIcons.close, "Cancel dictation", onCancel, iconSize = 18.dp)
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

/** Height of a bar at silence, as a share of the full height (desktop's REST). */
private const val REST = 0.12f

/** The still wave's shape: a hump with some ripple, so it reads as sound rather than a bar chart (desktop's). */
private fun stillShape(index: Int, bars: Int): Float {
    val hump = sin(PI * (index + 0.5) / bars)
    val ripple = 0.75 + 0.25 * sin(index * 1.7) * cos(index * 0.6)
    return (hump * ripple).toFloat()
}

/**
 * The level wave: one rounded bar per value, newest on the right, the oldest fading out on the left. With motion held
 * still the bars stay in one shape scaled by the loudest recent value.
 */
@Composable
private fun LevelWave(levels: List<Float>, color: Color, modifier: Modifier) {
    val still = Mousse.still
    Canvas(modifier) {
        val bars = levels.size
        if (bars == 0) return@Canvas
        val pitch = size.width / bars
        val width = minOf(3.dp.toPx(), pitch * 0.6f)
        val peak = if (still) levels.takeLast(4).maxOrNull() ?: 0f else 0f
        for (index in 0 until bars) {
            val value = (if (still) peak * stillShape(index, bars) else levels[index]).coerceIn(0f, 1f)
            val height = size.height * (REST + (1 - REST) * value)
            // The left fifth fades in, as desktop's mask does, so old bars leave quietly.
            val fade = if (still) 1f else ((index + 0.5f) / (bars * 0.2f)).coerceAtMost(1f)
            drawRoundRect(
                color.fade(fade),
                Offset(index * pitch + (pitch - width) / 2, (size.height - height) / 2),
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
