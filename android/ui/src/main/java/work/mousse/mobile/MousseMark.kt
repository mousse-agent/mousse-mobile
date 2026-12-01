package work.mousse.mobile

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Matrix
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathMeasure
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.setFrom
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.floor
import kotlin.math.min
import kotlin.math.tan
import kotlinx.coroutines.flow.first

/** One stroked part of the outline logo ([MousseLogo]): its ops as text, read on first use, split into contours. */
class LogoPart(ops: String, val width: Float) {
    private val numbers: FloatArray = ops.split(' ').let { parts -> FloatArray(parts.size) { parts[it].toFloat() } }
    val path: Path by lazy { opsPath(numbers) }

    /** Each `M` starts a contour; the draw-in traces them side by side, as desktop's dashes do. */
    internal val contours: List<Pair<Path, Float>> by lazy {
        val starts = mutableListOf<Int>()
        var i = 0
        while (i < numbers.size) {
            when (numbers[i].toInt()) {
                0 -> { starts += i; i += 3 }
                1 -> i += 3
                2 -> i += 7
                else -> i += 1
            }
        }
        starts.mapIndexed { index, start ->
            val end = starts.getOrNull(index + 1) ?: numbers.size
            val path = opsPath(numbers.copyOfRange(start, end))
            path to PathMeasure().apply { setPath(path, false) }.length
        }
    }
}

/** Desktop's draft length for a full glass (`FULL_GLASS_CHARS`). */
const val FULL_GLASS_CHARS = 200

/**
 * The animated Mousse mark of an empty thread, desktop's `EmptyThreadLogo` drawn natively on the 514-unit grid of its
 * outline logo: the outline traces itself in (440 ms a part, staggered as desktop's), then the swirl on top sways in
 * desktop's 9 s stop-motion loop, and a liquid rises in the glass as the draft grows ([fill], 0 to 1: a full glass at
 * [FULL_GLASS_CHARS] characters), its surface rolling while there is any. One frame loop drives it and only the drawing
 * reads the clock, so nothing recomposes per frame; like desktop's, it rests after 30 s without typing. With motion held
 * still it shows the drawn logo and the liquid's level without moving.
 */
@Composable
fun AnimatedMousseMark(fill: () -> Float, modifier: Modifier = Modifier, size: Dp = 72.dp) {
    val c = Mousse.colors
    val still = Mousse.still
    val clock = remember { mutableLongStateOf(0L) }
    val motion = remember { MarkMotion() }
    val level = rememberUpdatedState(fill)
    LaunchedEffect(still) {
        if (still) {
            motion.settle(level.value())
            clock.longValue = -1L
            return@LaunchedEffect
        }
        while (true) {
            withFrameNanos { now ->
                motion.step(now, level.value())
                clock.longValue = now
            }
            if (motion.resting) {
                // Desktop's ambient rest: hold the pose until the draft changes again.
                val held = level.value()
                snapshotFlow { level.value() }.first { it != held }
                motion.wake()
            }
        }
    }
    val body = if (c.dark) 0.3f else 0.24f
    Canvas(modifier.size(size).semantics { contentDescription = "Mousse" }) {
        clock.longValue // Redraw on every frame of the loop.
        val unit = this.size.minDimension / MousseLogo.grid
        // desktop's soft accent glow (a drop shadow there; a radial light here, which costs no blur).
        drawCircle(
            Brush.radialGradient(listOf(c.accent.fade(0.22f), c.accent.fade(0f)), center, this.size.minDimension * 0.62f),
            radius = this.size.minDimension * 0.62f,
        )
        scale(unit, unit, pivot = Offset.Zero) {
            // The liquid, clipped to the inner bowl, under the outline.
            val rise = 178f + (1f - motion.level) * 196f
            if (motion.level > 0.001f) {
                clipPath(MousseLogo.inner.path) {
                    translate(-motion.waveShift, rise) {
                        drawPath(liquidBody, c.accent.fade(body))
                        drawPath(liquidSurface, c.accent.fade(0.75f), style = Stroke(5f, cap = StrokeCap.Round))
                    }
                }
            }
            for ((part, delay, duration) in drawOrder) {
                val traced = motion.traced(delay, duration)
                if (traced <= 0f) continue
                if (part === MousseLogo.swirl) {
                    withTransform({ transform(motion.swirlMatrix()) }) { drawPart(part, traced, c.accent) }
                } else {
                    drawPart(part, traced, c.accent)
                }
            }
        }
    }
}

/** The parts in desktop's file order, each with its draw-in delay and length in ms (`empty-logo.css`). */
private val drawOrder: List<Triple<LogoPart, Int, Int>> by lazy {
    listOf(
        Triple(MousseLogo.stem, 110, 440),
        Triple(MousseLogo.swirl, 160, 440),
        Triple(MousseLogo.glass, 0, 440),
        Triple(MousseLogo.inner, 70, 440),
        Triple(MousseLogo.rim, 0, 440),
        Triple(MousseLogo.eyeLeft, 400, 200),
        Triple(MousseLogo.eyeRight, 400, 200),
    )
}

/** The liquid's rolling surface, desktop's `M-128 0` and fifteen `q16 -7 32 0 t32 0`. */
private val liquidSurface: Path by lazy {
    Path().apply {
        moveTo(-128f, 0f)
        var x = -128f
        repeat(30) { index ->
            quadraticTo(x + 16f, if (index % 2 == 0) -7f else 7f, x + 32f, 0f)
            x += 32f
        }
    }
}

private val liquidBody: Path by lazy {
    Path().apply {
        moveTo(-128f, 0f)
        var x = -128f
        repeat(30) { index ->
            quadraticTo(x + 16f, if (index % 2 == 0) -7f else 7f, x + 32f, 0f)
            x += 32f
        }
        lineTo(832f, 420f)
        lineTo(-128f, 420f)
        close()
    }
}

private fun DrawScope.drawPart(part: LogoPart, traced: Float, color: androidx.compose.ui.graphics.Color) {
    val stroke = Stroke(part.width, cap = StrokeCap.Round, join = StrokeJoin.Round)
    // Desktop's draw-in fades in over its first tenth.
    val alpha = (traced / 0.1f).coerceIn(0f, 1f)
    if (traced >= 1f) {
        drawPath(part.path, color, style = stroke)
        return
    }
    for ((path, length) in part.contours) {
        val piece = Path()
        PathMeasure().apply { setPath(path, false) }.getSegment(0f, length * traced, piece, true)
        drawPath(piece, color, alpha = alpha, style = stroke)
    }
}

/**
 * The mark's clock: the draw-in, the swirl's loop, the liquid following the draft, and its surface rolling. Plain
 * fields, not state; the composable's frame clock is what makes it redraw.
 */
private class MarkMotion {
    private var start = 0L
    private var now = 0L
    private var lastInput = 0L
    private var lastFill = -1f
    private var levelFrom = 0f
    private var levelTo = 0f
    private var levelSince = 0L
    private var settled = false

    var level = 0f
        private set
    var waveShift = 0f
        private set
    /** Thirty seconds without typing: the loop pauses, as desktop's ambient motion does. */
    var resting = false
        private set

    fun settle(fill: Float) {
        settled = true
        level = fill
        waveShift = 0f
    }

    fun wake() {
        resting = false
        lastInput = now
    }

    fun step(frame: Long, fill: Float) {
        settled = false
        if (start == 0L) {
            start = frame
            lastInput = frame
            levelSince = frame
        }
        now = frame
        val wanted = (fill * 100).toInt() / 100f
        if (wanted != lastFill) {
            if (lastFill >= 0f) lastInput = frame
            levelFrom = level
            levelTo = wanted
            levelSince = frame
            lastFill = wanted
        }
        // Desktop's 520 ms cubic-bezier(0.3, 0.7, 0.25, 1) for the level.
        val t = ((frame - levelSince) / 520e6f).coerceIn(0f, 1f)
        level = levelFrom + (levelTo - levelFrom) * cubicBezier(t, 0.3f, 0.7f, 0.25f, 1f)
        // The surface moves 64 units every 2.6 s in 32 steps.
        val wave = ((frame - start) % 2_600_000_000L) / 2.6e9f
        waveShift = if (levelTo > 0f) floor(wave * 32f) / 32f * 64f else 0f
        resting = frame - lastInput > 30_000_000_000L && t >= 1f
    }

    /** How far a part has traced itself in, 0 to 1. */
    fun traced(delay: Int, duration: Int): Float {
        if (settled) return 1f
        val ms = (now - start) / 1e6f - delay
        return cubicBezier((ms / duration).coerceIn(0f, 1f), 0.45f, 0f, 0.2f, 1f)
    }

    private val swirl = Matrix()
    private val pose = android.graphics.Matrix()

    /** The swirl's pose in its 9 s loop, about desktop's transform origin (49.8%, 29.57% of the grid). */
    fun swirlMatrix(): Matrix {
        val drawnAt = start + 650_000_000L
        pose.reset()
        if (!settled && now >= drawnAt) {
            val p = ((now - drawnAt) % 9_000_000_000L) / 9e9f
            val (rotate, skew, sx, sy) = wobblePose(p)
            val ox = 0.498f * MousseLogo.grid
            val oy = 0.2957f * MousseLogo.grid
            // CSS's rotate() skewX() scale() about the origin: scale first, then skew, then rotate.
            pose.setTranslate(ox, oy)
            pose.preRotate(rotate)
            pose.preSkew(tan(skew * PI.toFloat() / 180f), 0f)
            pose.preScale(sx, sy)
            pose.preTranslate(-ox, -oy)
        }
        swirl.setFrom(pose)
        return swirl
    }
}

/** Desktop's `empty-logo-wobble` keyframes: (at, rotate°, skewX°, scaleX, scaleY, stepped to the next). */
private val wobbleFrames = listOf(
    floatArrayOf(0f, 0f, 0f, 1f, 1f, 0f),
    floatArrayOf(0.20f, -9f, 4f, 1f, 1f, 1f),
    floatArrayOf(0.26f, -5.5f, 1.5f, 1.015f, 0.985f, 1f),
    floatArrayOf(0.31f, -7.5f, 3f, 1f, 1f, 0f),
    floatArrayOf(0.50f, 0f, 0f, 0.97f, 1.05f, 1f),
    floatArrayOf(0.55f, 0f, 0f, 1.025f, 0.975f, 1f),
    floatArrayOf(0.59f, 0f, 0f, 0.99f, 1.02f, 0f),
    floatArrayOf(0.70f, 9f, -4f, 1f, 1f, 1f),
    floatArrayOf(0.76f, 5.5f, -1.5f, 1.015f, 0.985f, 1f),
    floatArrayOf(0.81f, 7.5f, -3f, 1f, 1f, 0f),
    floatArrayOf(1f, 0f, 0f, 1f, 1f, 0f),
)

/** Desktop's `--empty-logo-wobble-ease`: a sine ease in and out held in 24 steps. */
private val wobbleSteps = floatArrayOf(
    0.0008f, 0.0076f, 0.0214f, 0.0427f, 0.0715f, 0.108f, 0.1522f, 0.2035f, 0.2616f, 0.3253f, 0.3933f, 0.4641f,
    0.5359f, 0.6067f, 0.6747f, 0.7384f, 0.7965f, 0.8478f, 0.892f, 0.9285f, 0.9573f, 0.9786f, 0.9924f, 0.9992f,
)

private fun wobblePose(p: Float): List<Float> {
    val next = wobbleFrames.indexOfFirst { it[0] > p }.let { if (it <= 0) wobbleFrames.lastIndex else it }
    val a = wobbleFrames[next - 1]
    val b = wobbleFrames[next]
    val local = ((p - a[0]) / (b[0] - a[0])).coerceIn(0f, 1f)
    val eased = if (a[5] == 1f) floor(local * 6f) / 6f else wobbleSteps[min((local * 24f).toInt(), 23)]
    return List(4) { i -> a[i + 1] + (b[i + 1] - a[i + 1]) * eased }
}

/** CSS's cubic-bezier(x1, y1, x2, y2) at time [t], solved for x by bisection. */
internal fun cubicBezier(t: Float, x1: Float, y1: Float, x2: Float, y2: Float): Float {
    if (t <= 0f) return 0f
    if (t >= 1f) return 1f
    fun curve(s: Float, p1: Float, p2: Float) = 3 * (1 - s) * (1 - s) * s * p1 + 3 * (1 - s) * s * s * p2 + s * s * s
    var lo = 0f
    var hi = 1f
    var s = t
    repeat(20) {
        s = (lo + hi) / 2
        if (curve(s, x1, x2) < t) lo = s else hi = s
    }
    return curve(s, y1, y2)
}
