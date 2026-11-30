package work.mousse.mobile

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import org.json.JSONObject
import uniffi.mousse_mobile_core.MobileBotRow
import uniffi.mousse_mobile_core.MobileBots
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.sin
import kotlin.math.sqrt

/** How much a face moves: all of desktop's motion, only its blinks (faces beside messages), or none. */
internal enum class FaceMotion { Live, Blink, Still }

/**
 * A bot's face, drawn the way desktop's hybrid face draws it: the clay body baked per state (Mousse Client's layers,
 * from the desktop shader) with the eyes moving on top: blinks, glances, breathing, a sway, and each state's own move.
 * A face picture the desktop drew of the look is replaced by this live drawing, as desktop never shows its own still;
 * any other `face.png` wins and moves as a whole. When the layers can't be read it draws desktop's flat face.
 * Motion holds still when the system's animations are off or battery saver is on, and stops off screen.
 */
@Composable
internal fun BotFace(
    row: MobileBotRow,
    picture: Bitmap?,
    size: Dp,
    modifier: Modifier = Modifier,
    label: String? = null,
    motion: FaceMotion = FaceMotion.Live,
    happy: Boolean = false,
) {
    val described = if (label != null) modifier.semantics { contentDescription = label } else modifier
    val assets = LocalContext.current.assets
    val (names, layers) = remember(assets, row.faceLayers, happy) {
        fun load(names: List<String>) = names.map { name ->
            synchronized(faceLayers) { faceLayers.get(name) } ?: runCatching {
                assets.open("bot-faces/$name").use { BitmapFactory.decodeStream(it) }
            }.getOrNull()?.let { FaceLayer(it.asImageBitmap(), name.contains("-eyes-"), eyeMiddle(it)) }
                ?.also { synchronized(faceLayers) { faceLayers.put(name, it) } }
        }
        val wanted = faceLayerNames(row.faceLayers, happy)
        val loaded = load(wanted)
        if (wanted != row.faceLayers && loaded.any { it == null }) row.faceLayers to load(row.faceLayers) else wanted to loaded
    }
    val drawn = layers.isNotEmpty() && layers.all { it != null }
    val state = names.firstOrNull()?.split('-')?.getOrNull(1) ?: "idle"
    val custom = picture?.takeIf { !row.faceDrawn || !drawn }?.asImageBitmap()
    val still = motion == FaceMotion.Still || Mousse.still
    val animator = remember(row.id) { FaceAnimator(row.id.hashCode()) }
    animator.set(state, animator.now)
    val clock = rememberFaceClock(if (still) FaceMotion.Still else motion, animator)
    val look = remember(row.appearance, state) { FaceLook.parse(row.appearance, state) }
    Canvas(described.size(size)) {
        val pose = animator.pose(clock.value, if (still) FaceMotion.Still else motion)
        when {
            custom != null -> posed(pose) {
                drawImage(custom, IntOffset.Zero, IntSize(custom.width, custom.height), IntOffset.Zero,
                    IntSize(this.size.width.toInt(), this.size.height.toInt()), filterQuality = FilterQuality.High)
            }
            // The baked layers end in a flat cut at the frame's bottom; keep that cut level when the face hops or leans.
            drawn -> clipRect(-this.size.width, -this.size.height, this.size.width * 2, this.size.height - bottomLift(pose, this.size)) {
                posed(pose) { for (layer in layers) drawLayer(layer!!, pose) }
            }
            else -> posed(pose) { drawFlatFace(look, pose.open) }
        }
        if (state == "paused") drawSleepMark(pose.z)
    }
}

/** Reads the bot's saved face picture once per look through the bots watch, keeping it in the bounded picture cache. */
@Composable
internal fun rememberBotPicture(owner: String, row: MobileBotRow, watcher: MobileBots?): Bitmap? {
    val key = listOf("botFace", owner, row.id, row.appearance)
    var bitmap by remember(key) { mutableStateOf(pictureCache.get(key)) }
    LaunchedEffect(key, watcher, row.faceDrawn) {
        // The desktop's own drawing of the look isn't needed: the phone draws the look live.
        if (bitmap != null || row.faceDrawn) return@LaunchedEffect
        val bytes = watcher?.face(row.id) ?: return@LaunchedEffect
        val decoded = withContext(Dispatchers.Default) { thumbnail(bytes) } ?: return@LaunchedEffect
        cachePicture(key, decoded)
        bitmap = decoded
    }
    return bitmap
}

/** The layers for the face, with desktop's happy pose (an idle face for a moment after a good run) swapped in. */
internal fun faceLayerNames(layers: List<String>, happy: Boolean): List<String> =
    if (happy && layers.firstOrNull()?.contains("-idle-") == true) layers.map { it.replaceFirst("-idle-", "-happy-") } else layers

private class FaceLayer(val image: ImageBitmap, val eyes: Boolean, val eyeMiddle: Float)

private val faceLayers = object : LruCache<String, FaceLayer>(8 * 1024 * 1024) {
    override fun sizeOf(key: String, value: FaceLayer): Int = value.image.width * value.image.height * 4
}

/** The vertical middle of what a layer draws (its eyes, for an eye layer), as a fraction of its height. */
private fun eyeMiddle(bitmap: Bitmap): Float {
    val w = bitmap.width
    val h = bitmap.height
    val pixels = IntArray(w * h)
    bitmap.getPixels(pixels, 0, w, 0, 0, w, h)
    var top = h
    var bottom = -1
    for (y in 0 until h) for (x in 0 until w) {
        if ((pixels[y * w + x] ushr 24) > 40) {
            if (y < top) top = y
            bottom = y
            break
        }
    }
    return if (bottom < 0) 0.6f else (top + bottom + 1) / 2f / h
}

/** Where a face is at one moment: how open its eyes are, where they look, and how the whole face leans, hops and breathes. */
internal data class FacePose(
    val open: Float = 1f,
    val lookX: Float = 0f,
    val lookY: Float = 0f,
    val roll: Float = 0f,
    val hop: Float = 0f,
    val squash: Float = 1f,
    /** The paused z: how far through its float (0 to 1), or 1 resting. */
    val z: Float = 1f,
)

/**
 * One face's motion: a port of desktop's `FaceMotion` (facePoses.ts) for a picture that can only lean, hop, breathe
 * and move its eyes. Each face starts at its own phase so a list doesn't move in step.
 */
internal class FaceAnimator(seed: Int) {
    private val random = java.util.Random(seed.toLong())
    private fun rnd(a: Float, b: Float) = a + random.nextFloat() * (b - a)
    private val t0 = rnd(0f, 40f)
    private var blinkAt = rnd(0.5f, 3f)
    private var nextGaze = 0f
    private var gaze = 0f
    private var gazeY = 0f
    private var lookX = 0f
    private var lookY = 0f
    private var last = -1f
    private var state = "idle"
    private var since = 0f
    var now = 0f
        private set

    fun set(state: String, t: Float) {
        if (state == this.state) return
        this.state = state
        since = t
    }

    /** When the next frame that changes anything is due, for faces that only blink. */
    fun nextChange(t: Float): Float = if (t < blinkAt) blinkAt - t else 0f

    fun pose(t: Float, motion: FaceMotion): FacePose {
        now = t
        if (motion == FaceMotion.Still) return FacePose(z = 1f)
        val dt = if (last < 0f) 0f else (t - last).coerceIn(0f, 0.1f)
        last = t
        val tt = t + t0
        val a = t - since
        var targetX = 0f
        var targetY = 0f
        var roll = 0f
        var hop = 0f
        val live = motion == FaceMotion.Live
        // Breathing belongs to a live face: one that only blinks is drawn only while it blinks.
        var squash = if (live) 1f + 0.012f * sin(tt * 2.1f) else 1f
        var z = 1f
        if (live) when (state) {
            "idle" -> {
                if (t > nextGaze) {
                    gaze = if (random.nextFloat() < 0.3f) 0f else rnd(-0.7f, 0.7f)
                    gazeY = rnd(-0.1f, 0.12f)
                    nextGaze = t + rnd(1.6f, 3.6f)
                }
                targetX = gaze
                targetY = gazeY
                roll = sin(tt * 0.7f) * 0.04f
            }
            "working" -> {
                // Reading the laptop: across in 85% of 1.9 s, back in the rest, with a small typing bob.
                val ph = (tt % 1.9f) / 1.9f
                targetX = if (ph < 0.85f) -0.55f + 1.1f * ph / 0.85f else 0.55f - 1.1f * (ph - 0.85f) / 0.15f
                targetY = -0.045f
                hop = 0.006f * sin(tt * 7f)
            }
            "needs_you" -> {
                // Two hops every three seconds, and a wave of the whole face.
                val c = a % 3f
                for (start in listOf(0f, 0.5f)) {
                    val (h, q) = hopAt((c - start) / 0.42f)
                    hop += h * 0.08f
                    squash *= q
                }
                roll = 0.04f * sin(tt * 2f)
                targetY = 0.02f
            }
            "stuck" -> {
                targetX = if (sin(tt * 0.8f) > 0f) 0.3f else -0.3f
                val c = tt % 4.5f
                if (c < 0.45f) roll += 0.035f * sin(tt * 45f) * sin(PI.toFloat() * c / 0.45f)
            }
            "paused" -> {
                squash = 1f + 0.035f * sin(tt * 1.6f)
                // The z floats up three times when the bot pauses, in steps, then rests visible.
                z = if (a < 7.8f) ((a % 2.6f) / 2.6f * 16f).toInt() / 16f else 1f
            }
            "happy" -> {
                val (h, q) = hopAt((a % 1.5f) / 0.4f)
                hop += h * 0.05f
                squash *= q
                roll = 0.1f * sin(tt * 3.4f)
            }
        }
        val k = 1f - exp(-dt * 9f)
        lookX += (targetX - lookX) * k
        lookY += (targetY - lookY) * k
        var open = 1f
        if (state in blinking) {
            if (t > blinkAt + 0.17f) blinkAt = t + if (random.nextFloat() < 0.2f) 0.25f else rnd(2.2f, 5f)
            val u = (t - blinkAt) / 0.17f
            if (u > 0f && u < 1f) open = 1f - 0.95f * sin(PI.toFloat() * u)
        }
        return FacePose(open, lookX, lookY, roll, hop, squash, z)
    }

    private companion object {
        /** States whose eyes are open, so they blink. */
        val blinking = setOf("idle", "working", "needs_you", "stuck")

        /** Desktop's hop: a crouch, a stretched flight and a landing squash. Returns height 0..1 and vertical scale. */
        fun hopAt(u: Float): Pair<Float, Float> = when {
            u < 0f || u > 1.3f -> 0f to 1f
            u < 0.18f -> 0f to 1f - 0.13f * sin(PI.toFloat() * u / 0.18f)
            u < 1f -> {
                val v = (u - 0.18f) / 0.82f
                sin(PI.toFloat() * v) to 1f + 0.07f * sin(PI.toFloat() * v)
            }
            else -> 0f to 1f - 0.11f * sin(PI.toFloat() * (u - 1f) / 0.3f)
        }
    }
}

/**
 * The face's clock in seconds. A live face moves every frame; a face that only blinks wakes for its blinks; a still
 * face never ticks. The loop belongs to the face's place on screen, so it stops when the face scrolls away.
 */
@Composable
private fun rememberFaceClock(motion: FaceMotion, animator: FaceAnimator): State<Float> {
    val clock = remember { mutableFloatStateOf(0f) }
    LaunchedEffect(motion) {
        if (motion == FaceMotion.Still) return@LaunchedEffect
        val start = withFrameNanos { it } - (clock.floatValue * 1e9f).toLong()
        while (true) {
            if (motion == FaceMotion.Blink) {
                val wait = animator.nextChange(clock.floatValue)
                if (wait > 0.05f) delay((wait * 1000).toLong() - 30)
            }
            withFrameNanos { clock.floatValue = (it - start) / 1e9f }
        }
    }
    return clock
}

/** Leans, hops and breathes the whole face about its feet. */
private inline fun DrawScope.posed(pose: FacePose, draw: DrawScope.() -> Unit) {
    val feet = Offset(size.width / 2f, size.height * 0.92f)
    withTransform({
        translate(0f, -pose.hop * size.height)
        rotate(Math.toDegrees(pose.roll.toDouble()).toFloat(), feet)
        scale(1f / sqrt(pose.squash), pose.squash, feet)
    }, draw)
}

/** How far a posed face's bottom edge rises at its highest point: the hop, the lean of its corners and a crouch. */
internal fun bottomLift(pose: FacePose, size: Size): Float =
    max(0f, pose.hop) * size.height + abs(sin(pose.roll)) * size.width / 2f + max(0f, 1f - pose.squash) * size.height * 0.08f

private fun DrawScope.drawLayer(layer: FaceLayer, pose: FacePose) {
    val target = IntSize(size.width.toInt(), size.height.toInt())
    val source = IntSize(layer.image.width, layer.image.height)
    if (!layer.eyes) {
        drawImage(layer.image, IntOffset.Zero, source, IntOffset.Zero, target, filterQuality = FilterQuality.High)
        return
    }
    val middle = Offset(size.width / 2f, size.height * layer.eyeMiddle)
    withTransform({
        translate(pose.lookX * size.width * 0.05f, -pose.lookY * size.height * 0.12f)
        scale(1f, pose.open.coerceAtLeast(0.05f), middle)
    }) {
        drawImage(layer.image, IntOffset.Zero, source, IntOffset.Zero, target, filterQuality = FilterQuality.High)
    }
}

/** Desktop's sleep mark: a small z at the top right, floating up and fading while it rises. */
private fun DrawScope.drawSleepMark(progress: Float) {
    val u = progress.coerceIn(0f, 1f)
    val alpha = if (u >= 1f) 0.9f else (if (u < 0.3f) u / 0.3f * 0.95f else 0.95f * (1f - (u - 0.3f) / 0.7f))
    val unit = size.minDimension
    val side = unit * 0.16f
    val origin = Offset(unit * 0.74f + if (u < 1f) u * unit * 0.06f else 0f, unit * 0.04f - if (u < 1f) (u - 0.5f) * unit * 0.12f else 0f)
    val z = Path().apply {
        moveTo(origin.x, origin.y)
        lineTo(origin.x + side, origin.y)
        lineTo(origin.x, origin.y + side)
        lineTo(origin.x + side, origin.y + side)
    }
    drawPath(z, Color(0xFFB8A9F6).copy(alpha = alpha), style = Stroke(unit * 0.035f, cap = StrokeCap.Round, join = StrokeJoin.Round))
}

/** The look fields the flat face uses, read like desktop's normalizeBotLook (unknown values become the defaults). */
internal data class FaceLook(val colour: Long, val accessory: Long?, val mousse: Boolean, val whiteEyes: Boolean, val state: String) {
    companion object {
        private val colours = mapOf(
            "coral" to 0xFFFF5245, "orange" to 0xFFFF7414, "yellow" to 0xFFFFC414, "green" to 0xFF22D36F,
            "teal" to 0xFF00B8A3, "blue" to 0xFF2B74FF, "purple" to 0xFF9150FF, "pink" to 0xFFFF3D9E,
        )
        private val accessories = mapOf(
            "headphones" to 0xFF232327, "glasses" to 0xFF1C1C1F, "beret" to 0xFF232326, "goggles" to 0xFF7A4A2E,
            "beanie" to 0xFF8E8A86, "cap" to 0xFF2B3F6E, "crown" to 0xFFE8B931, "bow_tie" to 0xFF1E1E22,
            "scarf" to 0xFFB8323F, "chef_hat" to 0xFFF3F1EC, "hood" to 0xFF8F939C,
        )

        fun parse(appearance: String, state: String): FaceLook {
            val look = runCatching { JSONObject(appearance) }.getOrNull()
            val colourName = look?.optString("colour").orEmpty()
            val colour = colours[colourName] ?: 0xFFFF5245
            val mousse = look?.optString("kind") == "mousse"
            val eyeColour = look?.optString("eyeColour")
            val whiteEyes = when (eyeColour) {
                "white" -> true
                "black" -> false
                else -> mousse && whiteEyesSuit(colour)
            }
            return FaceLook(colour, accessories[look?.optString("accessory")], mousse, whiteEyes, state)
        }

        /** Desktop's whiteEyesSuit: white eyes when the body colour at eye height has luminance under 0.3. */
        private fun whiteEyesSuit(argb: Long): Boolean {
            val lin = listOf(16, 8, 0).map { shift ->
                val c = ((argb shr shift) and 0xFF) / 255.0 * 0.89
                if (c <= 0.03928) c / 12.92 else Math.pow((c + 0.055) / 1.055, 2.4)
            }
            return 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2] < 0.3
        }
    }
}

private val mousseBody: Path by lazy { svgPath(MOUSSE_BODY) }
private val mousseGlass: Path by lazy { svgPath(MOUSSE_GLASS) }

/** Desktop's flat face on its 40-unit grid; `open` closes the eyes for a blink. */
internal fun DrawScope.drawFlatFace(look: FaceLook, open: Float = 1f) {
    val unit = size.minDimension / 40f
    val body = Color(look.colour)
    val asleep = look.state == "paused" || look.state == "happy"
    val tall = look.state == "needs_you"
    scale(unit, unit, pivot = Offset.Zero) {
        if (look.mousse) {
            fun mix(a: Color, b: Color, t: Float) = Color(a.red + (b.red - a.red) * t, a.green + (b.green - a.green) * t, a.blue + (b.blue - a.blue) * t)
            val deep = Color(body.red * 0.3f, body.green * 0.26f, body.blue * 0.38f)
            drawPath(mousseBody, Brush.verticalGradient(
                0f to mix(body, Color.White, 0.5f), 0.35f to mix(body, Color.White, 0.62f), 0.55f to mix(body, Color.White, 0.3f),
                0.78f to mix(body, Color.Black, 0.14f), 1f to mix(body, deep, 0.7f), startY = 3f, endY = 36.6f,
            ))
            drawPath(mousseGlass, mix(body, Color.Black, 0.24f), style = Stroke(0.9f, join = StrokeJoin.Round))
            drawLine(mix(body, Color.White, 0.35f), Offset(7.4f, 12.3f), Offset(32.6f, 12.3f), 1.1f, StrokeCap.Round)
            val ink = if (look.whiteEyes) Color.White else Color(0xFF0E0B14)
            eyes(ink, asleep, 16.7f, 23.3f, 29.2f, 1.9f, (if (tall) 3.2f else 2.6f) * open.coerceAtLeast(0.08f))
        } else {
            drawCircle(body, 7f, Offset(10f, 11f))
            drawCircle(body, 7f, Offset(30f, 11f))
            drawCircle(body, 14f, Offset(20f, 23f))
            val ink = if (look.whiteEyes) Color(0xFFF2F2F0) else Color(0xFF1C1C1F)
            eyes(ink, asleep, 15.5f, 24.5f, 21.5f, 1.8f, (if (tall) 3f else 2.4f) * open.coerceAtLeast(0.08f))
            drawCircle(Color(0xFF1C1C1F), 1.3f, Offset(20f, 27f))
        }
        look.accessory?.let {
            drawCircle(Color(it), 5f, Offset(33f, 33f))
            drawCircle(Color.White, 5f, Offset(33f, 33f), style = Stroke(1.5f))
        }
    }
}

private fun DrawScope.eyes(ink: Color, asleep: Boolean, left: Float, right: Float, y: Float, rx: Float, ry: Float) {
    if (asleep) {
        drawLine(ink, Offset(left - 2f, y + 0.5f), Offset(left + 1.5f, y + 0.5f), 1.6f, StrokeCap.Round)
        drawLine(ink, Offset(right - 1.5f, y + 0.5f), Offset(right + 2f, y + 0.5f), 1.6f, StrokeCap.Round)
    } else for (x in listOf(left, right)) {
        drawOval(ink, Offset(x - rx, y - ry), Size(rx * 2, ry * 2))
    }
}

/** The polyline paths desktop traced from the shader (M and L only). */
private fun svgPath(d: String): Path = Path().apply {
    Regex("([MLZ])([^MLZ]*)").findAll(d).forEach { match ->
        val nums = match.groupValues[2].trim().split(Regex("[ ,]+")).filter { it.isNotEmpty() }.map { it.toFloat() }
        when (match.groupValues[1]) {
            "M" -> moveTo(nums[0], nums[1])
            "L" -> lineTo(nums[0], nums[1])
            else -> close()
        }
    }
}

private const val MOUSSE_BODY = "M20 36.6L23.6 36.2L27 35.5L29.8 33.8L31.6 31.2L32.6 27.9L32.8 24.4L32.5 21.1L32.1 18.2L31.4 16.8L30.7 15.5L29.3 14.2L27.8 13.2L27 12.4L26.7 11.4L26.1 10.6L25.2 9.6L24.1 8.8L23.2 7.9L22.5 6.9L22.2 6.1L22.2 5.1L22.8 4.2L23.3 3.5L23 3.1L22.1 3.5L21.2 4.2L20.3 5.1L19.6 6.1L18.9 6.9L18.4 7.9L18 8.8L18 9.6L17.8 10.6L17.5 11.4L16.6 12.4L15.2 13.2L13.1 14.2L10.5 15.5L8.9 16.8L7.9 18.2L7.5 21.1L7.2 24.4L7.4 27.9L8.4 31.2L10.2 33.8L13 35.5L16.4 36.2Z"
private const val MOUSSE_GLASS = "M7.8 12.3L7.6 15.1L7.1 17.8L6.6 20.4L6.3 23.6L6.4 25.9L6.7 28.6L7.6 31.2L9.2 33.5L11 35.1L15.1 36.6L20 37L24.9 36.6L29 35.1L30.8 33.5L32.4 31.2L33.3 28.6L33.6 25.9L33.7 23.6L33.4 20.4L32.9 17.8L32.4 15.1L32.2 12.3"
