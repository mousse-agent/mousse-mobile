package work.mousse.mobile

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.addOutline
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/**
 * Desktop's lit surfaces (polish.css "Specular lighting" and specular.css), drawn natively:
 * - the specular ring: a 1dp edge brightest along the top, faint halfway down and gone at the bottom, in place of a
 *   border;
 * - a radial sheen falling from the top (125% × 78% at 50% −8%);
 * - a hairline glint along the top edge, 46% wide, fading out before the corners;
 * - on light, no glint or sheen: a white surface with a hairline and desktop's soft two-layer shadow.
 * Everything is drawn in one pass behind the content, so it costs no extra layers while a list scrolls.
 */
internal enum class LitKind { Card, Composer, Sheet, Pill }

@Composable
internal fun Modifier.lit(
    shape: Shape,
    fill: Color = Mousse.colors.raised,
    kind: LitKind = LitKind.Card,
    glintAt: State<Float>? = null,
): Modifier {
    val c = Mousse.colors
    val glint = if (kind == LitKind.Composer) c.glintComposer else c.glint
    val sheenTop = if (kind == LitKind.Composer) c.sheenComposerTop else c.sheenTop
    val sheenMid = if (kind == LitKind.Composer) c.sheenComposerMid else c.sheenMid
    val shadowed = if (!c.dark && kind != LitKind.Sheet) {
        this.shadow(if (kind == LitKind.Card) 3.dp else 8.dp, shape, clip = false, ambientColor = c.shadow, spotColor = c.shadow)
    } else this
    return shadowed.drawWithCache {
        val outline = shape.createOutline(size, layoutDirection, this)
        val path = Path().apply { addOutline(outline) }
        val ring = if (c.dark) {
            Brush.verticalGradient(0f to c.specularTop, 0.55f to c.specularMid, 1f to Color.Transparent)
        } else SolidColor(c.line)
        // The sheen is an ellipse 125% of the width across and 78% of the height down, centred 8% above the top.
        val rx = size.width * 1.25f
        val ry = size.height * 0.78f
        val centre = Offset(size.width / 2f, -size.height * 0.08f)
        val sheen = Brush.radialGradient(0f to sheenTop, 0.34f to sheenMid, 0.64f to Color.Transparent, center = centre, radius = rx)
        val hairline = 1.dp.toPx()
        onDrawBehind {
            clipPath(path) {
                drawRect(fill)
                if (sheenTop.alpha > 0f) scale(1f, ry / rx, pivot = centre) { drawCircle(sheen, rx, centre) }
                if (glint.alpha > 0f && kind != LitKind.Sheet) {
                    val width = size.width * 0.46f
                    val left = size.width * (glintAt?.value ?: 0.5f) - width / 2f
                    drawRect(
                        Brush.horizontalGradient(listOf(Color.Transparent, glint, Color.Transparent), left, left + width),
                        Offset(left, 0f), Size(width, hairline),
                    )
                }
                // A 2dp stroke centred on the outline, clipped to the inside: a 1dp ring.
                drawPath(path, ring, style = Stroke(hairline * 2f))
            }
        }
    }
}

/** The usual raised card: [lit] on the card shape. */
@Composable
internal fun Modifier.litCard(): Modifier = lit(MousseShapes.card)

/**
 * specular.css's selected row: a soft horizontal band of light (a shade on light) and a 1dp edge with the same band,
 * fading towards the bottom. The band's middle drifts slowly left and right over five seconds, a few steps a second;
 * it holds still when motion is reduced or battery saver is on.
 */
@Composable
internal fun Modifier.selectedBand(shape: Shape): Modifier {
    val c = Mousse.colors
    val drift = if (Mousse.still) remember { mutableFloatStateOf(0.5f) } else {
        val motion = rememberInfiniteTransition(label = "Selected band")
        motion.animateFloat(
            0.3f, 0.7f,
            infiniteRepeatable(tween(5000, easing = { (it * 75f).toInt() / 75f }), RepeatMode.Reverse),
            label = "Band drift",
        )
    }
    return drawWithCache {
        val outline = shape.createOutline(size, layoutDirection, this)
        val path = Path().apply { addOutline(outline) }
        val hairline = 1.dp.toPx()
        onDrawBehind {
            // The band is twice the row's width; at position p its middle sits at (1 − p) of the row.
            val middle = size.width * (1f - drift.value)
            fun band(edge: Color, mid: Color) = Brush.horizontalGradient(
                0f to edge, 0.25f to edge, 0.5f to mid, 0.75f to edge, 1f to edge,
                startX = middle - size.width, endX = middle + size.width,
            )
            clipPath(path) {
                drawRect(band(c.bandEdge, c.bandMid))
                // The edge: the band's light along the top, gone by the bottom.
                drawPath(path, band(c.bandRingEdge, c.bandRingMid), style = Stroke(hairline * 2f))
                drawRect(
                    Brush.verticalGradient(0.45f to Color.Transparent, 1f to c.canvas.copy(alpha = 0.75f)),
                    topLeft = Offset(0f, size.height - hairline), size = Size(size.width, hairline),
                )
            }
        }
    }
}

/**
 * Desktop's working shimmer: the words in their colour with a soft light passing across them every 1.2 s. Plain when
 * motion is reduced or battery saver is on. Only the drawing changes as it moves, so nothing recomposes.
 */
@Composable
internal fun ShimmerText(text: String, style: TextStyle, color: Color, modifier: Modifier = Modifier) {
    val still = Mousse.still
    val phase = if (still) null else {
        val motion = rememberInfiniteTransition(label = "Shimmer")
        motion.animateFloat(0f, 1f, infiniteRepeatable(tween(1200, easing = LinearEasing)), label = "Shimmer pass")
    }
    val light = if (Mousse.colors.dark) Color.White else Mousse.colors.text
    Text(
        text, style = style, color = color, maxLines = 1, overflow = TextOverflow.Ellipsis,
        modifier = if (phase == null) modifier else modifier
            .graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)
            .drawWithContent {
                drawContent()
                val band = size.width * 0.45f
                val left = -band + (size.width + band * 2f) * phase.value - band / 2f
                drawRect(
                    Brush.horizontalGradient(listOf(Color.Transparent, light.copy(alpha = 0.85f), Color.Transparent), left, left + band),
                    blendMode = BlendMode.SrcAtop,
                )
            },
    )
}
