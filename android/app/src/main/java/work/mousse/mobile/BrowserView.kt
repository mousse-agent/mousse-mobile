package work.mousse.mobile

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.animation.core.animateOffsetAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.rememberTransformableState
import androidx.compose.foundation.gestures.transformable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import java.util.Arrays
import kotlin.math.roundToInt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.mousse_mobile_core.MobileBrowserState
import uniffi.mousse_mobile_core.MobileBrowserView
import uniffi.mousse_mobile_core.MobileSessions

/** A bot's browser as the phone last heard it, with its newest picture decoded. */
internal class BrowserShown(val view: MobileBrowserView, val picture: Bitmap?)

/** How closely the phone watches: the panel's full view, or the small window over the chat (less data). */
internal enum class BrowserWatch(val fps: Int) { Full(5), Mini(2) }

/**
 * Watches a bot's browser while [watch] is set; each new picture is decoded off the main thread. Null until the
 * computer answers, and again when watching stops.
 */
@Composable
internal fun rememberBotBrowser(sessions: MobileSessions, computer: String, bot: String, watch: BrowserWatch?): BrowserShown? {
    val core = LocalCoreObjects.current
    val density = LocalDensity.current
    var shown by remember(computer, bot) { mutableStateOf<BrowserShown?>(null) }
    val width = if (watch == BrowserWatch.Mini) 480 else (with(density) { 400.dp.toPx() }).roundToInt().coerceIn(480, 1280)
    LaunchedEffect(sessions, computer, bot, watch) {
        if (watch == null) {
            shown = null
            return@LaunchedEffect
        }
        try {
            val watcher = core.botBrowser(sessions, computer, bot, width.toUInt(), watch.fps.toUInt())
            var lastPicture = 0
            try {
                var next = watcher.current()
                while (true) {
                    val frame = next.frame
                    val hash = frame?.let { Arrays.hashCode(it.jpeg) } ?: 0
                    val picture = if (frame != null && hash != lastPicture) {
                        withContext(Dispatchers.Default) { BitmapFactory.decodeByteArray(frame.jpeg, 0, frame.jpeg.size) }
                    } else shown?.picture.takeIf { frame != null }
                    lastPicture = hash
                    shown = BrowserShown(next, picture)
                    next = watcher.next(next.revision)
                }
            } finally {
                watcher.stop()
                watcher.destroy()
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            shown = null
        }
    }
    return shown
}

/** The browser's picture at its own ratio: pinch or double-tap to zoom, drag to look around once zoomed. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun ZoomableFrame(picture: Bitmap, label: String, modifier: Modifier = Modifier) {
    var scale by remember { mutableFloatStateOf(1f) }
    var offset by remember { mutableStateOf(Offset.Zero) }
    val transform = rememberTransformableState { zoom, pan, _ ->
        scale = (scale * zoom).coerceIn(1f, 5f)
        offset = if (scale == 1f) Offset.Zero else offset + pan
    }
    Box(
        modifier.fillMaxWidth().aspectRatio(picture.width.toFloat() / picture.height.coerceAtLeast(1))
            .clip(MousseShapes.control).background(Color.White)
            .border(1.dp, Mousse.colors.lineStrong, MousseShapes.control),
    ) {
        Image(
            picture.asImageBitmap(), label,
            Modifier.fillMaxSize()
                // Not zoomed, a sideways drag is the panel's swipe; zoomed, it looks around the page.
                .transformable(transform, canPan = { scale > 1f })
                .pointerInput(Unit) {
                    detectTapGestures(onDoubleTap = {
                        if (scale > 1f) { scale = 1f; offset = Offset.Zero } else scale = 2.5f
                    })
                }
                .graphicsLayer(scaleX = scale, scaleY = scale, translationX = offset.x, translationY = offset.y),
            contentScale = ContentScale.Fit,
        )
    }
}

/**
 * The bot's browser in a small window over the chat, like picture-in-picture: view only, dragged to any corner, tapped
 * to open the panel's Browser, closed with its X.
 */
@Composable
internal fun BrowserMiniPlayer(shown: BrowserShown?, botName: String, expand: () -> Unit, close: () -> Unit, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    val density = LocalDensity.current
    // Between the top bar and the composer, so it never covers Back or the message field.
    BoxWithConstraints(modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)
        .padding(start = 12.dp, end = 12.dp, top = 76.dp, bottom = 96.dp)) {
        val width = 176.dp
        val ratio = shown?.picture?.let { it.width.toFloat() / it.height.coerceAtLeast(1) } ?: (16f / 10f)
        val height = width / ratio + 48.dp
        val maxX = with(density) { (maxWidth - width).toPx().coerceAtLeast(0f) }
        val maxY = with(density) { (maxHeight - height).toPx().coerceAtLeast(0f) }
        var corner by remember { mutableStateOf(Offset(1f, 0.62f)) }
        var drag by remember { mutableStateOf<Offset?>(null) }
        val target = drag ?: Offset(corner.x * maxX, corner.y * maxY)
        val position by animateOffsetAsState(target, if (drag != null || Mousse.reduceMotion) tween(0) else tween(220), label = "Mini player")
        Column(
            Modifier.offset { IntOffset(position.x.roundToInt(), position.y.roundToInt()) }
                .width(width)
                .shadow(12.dp, MousseShapes.card)
                .clip(MousseShapes.card)
                .background(c.elevated)
                .pointerInput(maxX, maxY) {
                    detectDragGestures(
                        onDragStart = { drag = Offset(corner.x * maxX, corner.y * maxY) },
                        onDragEnd = {
                            val at = drag ?: return@detectDragGestures
                            // Settles in the nearer corner, so it never sits over the middle of the chat.
                            corner = Offset(if (at.x > maxX / 2) 1f else 0f, if (at.y > maxY / 2) 1f else 0f)
                            drag = null
                        },
                        onDragCancel = { drag = null },
                    ) { change, amount ->
                        change.consume()
                        val now = drag ?: return@detectDragGestures
                        drag = Offset((now.x + amount.x).coerceIn(0f, maxX), (now.y + amount.y).coerceIn(0f, maxY))
                    }
                }
                .clickable(role = Role.Button, onClickLabel = "Open the browser") { expand() }
                .semantics { contentDescription = "$botName's browser, live" },
        ) {
            Row(Modifier.fillMaxWidth().height(48.dp).padding(start = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(6.dp).clip(MousseShapes.pill).background(if (shown?.view?.state == MobileBrowserState.LIVE) c.danger else c.textMuted))
                Spacer(Modifier.width(6.dp))
                Text(shown?.view?.title ?: "Browser", style = Mousse.type.caption, color = c.textSecondary, maxLines = 1,
                    overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                IconButton(MousseIcons.close, "Stop watching", close, iconSize = 16.dp)
            }
            val picture = shown?.picture
            if (picture != null) {
                Image(picture.asImageBitmap(), null, Modifier.fillMaxWidth().aspectRatio(ratio).background(Color.White), contentScale = ContentScale.Fit)
            } else {
                Box(Modifier.fillMaxWidth().aspectRatio(ratio).background(c.sunken), contentAlignment = Alignment.Center) {
                    Spinner(16.dp, c.textMuted)
                }
            }
        }
    }
}
