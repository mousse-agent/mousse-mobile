package work.mousse.mobile

import android.util.LruCache
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Canvas as BitmapCanvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * An icon on a 24-unit grid, from the one catalogue: a line icon from design/mobile-icons.json ([MousseIcons]) or a
 * provider's logo from design/provider-icons ([MousseMarks]). Ops are those of scripts/generate-mobile-tokens.py.
 */
class MousseIcon(
    val name: String,
    val stroke: FloatArray? = null,
    val fill: FloatArray? = null,
    val circles: FloatArray? = null,
    val fillCircles: FloatArray? = null,
    val rects: FloatArray? = null,
    val fillRects: FloatArray? = null,
    /** A logo's filled shapes, painted in order. */
    val layers: List<MarkLayer>? = null,
) {
    val strokePath: Path? by lazy { stroke?.let(::opsPath) }
    val fillPath: Path? by lazy { fill?.let(::opsPath) }

    /** A provider's logo rather than a line icon. */
    val isMark: Boolean get() = layers != null
}

/**
 * How a logo's shape is filled. Gradients are in grid units, with no matrix of their own: the generator folds a logo's
 * gradient transforms into their end points (a shader with its own matrix crashes Android's emulated GPU).
 */
sealed class MarkPaint {
    /** In the icon's tint (the logo's `currentColor`). */
    class Tint(val alpha: Float = 1f) : MarkPaint()
    class Solid(val argb: Long) : MarkPaint()
    /** From (x1, y1) to (x2, y2). */
    class Linear(val points: FloatArray, val offsets: FloatArray, val colors: LongArray) : MarkPaint()
    /** Round, at (cx, cy) with a radius. */
    class Radial(val circle: FloatArray, val offsets: FloatArray, val colors: LongArray) : MarkPaint()
}

/** One filled shape of a logo: its ops as text (read once, on first use of the logo). */
class MarkLayer(ops: String, val evenOdd: Boolean, val paint: MarkPaint) {
    val ops: FloatArray = ops.split(' ').let { parts -> FloatArray(parts.size) { parts[it].toFloat() } }
    internal val path: Path by lazy { opsPath(this.ops).apply { if (evenOdd) fillType = PathFillType.EvenOdd } }
    internal val brush: Brush? by lazy { gradientBrush(paint) }
}

internal fun opsPath(ops: FloatArray): Path = Path().apply {
    var i = 0
    while (i < ops.size) {
        when (ops[i].toInt()) {
            0 -> { moveTo(ops[i + 1], ops[i + 2]); i += 3 }
            1 -> { lineTo(ops[i + 1], ops[i + 2]); i += 3 }
            2 -> { cubicTo(ops[i + 1], ops[i + 2], ops[i + 3], ops[i + 4], ops[i + 5], ops[i + 6]); i += 7 }
            else -> { close(); i += 1 }
        }
    }
}

private fun gradientBrush(paint: MarkPaint): Brush? = when (paint) {
    is MarkPaint.Linear -> Brush.linearGradient(
        *stops(paint.offsets, paint.colors), start = Offset(paint.points[0], paint.points[1]), end = Offset(paint.points[2], paint.points[3]),
    )
    is MarkPaint.Radial -> Brush.radialGradient(*stops(paint.offsets, paint.colors), center = Offset(paint.circle[0], paint.circle[1]), radius = paint.circle[2])
    else -> null
}

private fun stops(offsets: FloatArray, colors: LongArray): Array<Pair<Float, Color>> =
    Array(offsets.size) { offsets[it] to Color(colors[it]) }

/** Logos drawn so far, by name, pixel size and tint, up to 4 MB of pixels. */
private val markBitmaps = object : LruCache<String, ImageBitmap>(4 * 1024 * 1024) {
    override fun sizeOf(key: String, value: ImageBitmap): Int = value.width * value.height * 4
}

/**
 * A logo drawn once on the CPU at its exact pixel size, then shown as a bitmap: crisp, the same on every device, and
 * never through the GPU's path and gradient code (Android's emulated GPU crashed drawing logos directly).
 */
internal fun markBitmap(icon: MousseIcon, px: Int, tint: Color): ImageBitmap {
    val key = "${icon.name}|$px|${tint.toArgb()}"
    markBitmaps.get(key)?.let { return it }
    val bitmap = ImageBitmap(px, px)
    CanvasDrawScope().draw(Density(1f), LayoutDirection.Ltr, BitmapCanvas(bitmap), Size(px.toFloat(), px.toFloat())) {
        scale(px / 24f, px / 24f, pivot = Offset.Zero) { icon.layers?.forEach { drawLayer(it, tint) } }
    }
    markBitmaps.put(key, bitmap)
    return bitmap
}

private fun DrawScope.drawLayer(layer: MarkLayer, tint: Color) {
    when (val paint = layer.paint) {
        is MarkPaint.Tint -> drawPath(layer.path, tint, alpha = paint.alpha)
        is MarkPaint.Solid -> drawPath(layer.path, Color(paint.argb))
        else -> layer.brush?.let { drawPath(layer.path, it) }
    }
}

/**
 * Draws any icon of the catalogue. A line icon is drawn in [tint]; a logo keeps its own colours, and its one-ink parts
 * (and one-ink logos such as OpenAI's) follow [tint], so they read on light and dark.
 */
@Composable
fun Icon(icon: MousseIcon, tint: Color, modifier: Modifier = Modifier, size: Dp = 20.dp, weight: Float = 1.75f) {
    if (icon.isMark) {
        val px = with(LocalDensity.current) { size.roundToPx() }.coerceAtLeast(1)
        val bitmap = remember(icon, px, tint) { markBitmap(icon, px, tint) }
        Canvas(modifier.size(size)) { drawImage(bitmap) }
        return
    }
    Canvas(modifier.size(size)) {
        val unit = this.size.minDimension / 24f
        val line = Stroke(width = weight * unit, cap = StrokeCap.Round, join = StrokeJoin.Round)
        scale(unit, unit, pivot = Offset.Zero) {
            icon.strokePath?.let { drawPath(it, tint, style = Stroke(weight, cap = StrokeCap.Round, join = StrokeJoin.Round)) }
            icon.fillPath?.let { drawPath(it, tint) }
        }
        icon.circles?.let { c ->
            for (i in c.indices step 3) drawCircle(tint, c[i + 2] * unit, Offset(c[i] * unit, c[i + 1] * unit), style = line)
        }
        icon.fillCircles?.let { c ->
            for (i in c.indices step 3) drawCircle(tint, c[i + 2] * unit, Offset(c[i] * unit, c[i + 1] * unit))
        }
        icon.rects?.let { r ->
            for (i in r.indices step 5) drawRoundRect(tint, Offset(r[i] * unit, r[i + 1] * unit),
                Size(r[i + 2] * unit, r[i + 3] * unit), CornerRadius(r[i + 4] * unit), style = line)
        }
        icon.fillRects?.let { r ->
            for (i in r.indices step 5) drawRoundRect(tint, Offset(r[i] * unit, r[i + 1] * unit),
                Size(r[i + 2] * unit, r[i + 3] * unit), CornerRadius(r[i + 4] * unit))
        }
    }
}
