package work.mousse.mobile

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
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

/** The bot's browser in a small window over the chat: view only, tapped to open the panel's Browser, closed with its X. */
@Composable
internal fun BrowserMiniPlayer(shown: BrowserShown?, botName: String, expand: () -> Unit, close: () -> Unit, modifier: Modifier = Modifier) {
    PictureWindow(
        title = shown?.view?.title ?: "Browser", picture = shown?.picture, live = shown?.view?.state == MobileBrowserState.LIVE,
        description = "$botName's browser, live", openLabel = "Open the browser", closeLabel = "Stop watching",
        open = expand, close = close,
        // Between the top bar and the composer, so it never covers Back or the message field.
        modifier = modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)
            .padding(start = 12.dp, end = 12.dp, top = 76.dp, bottom = 96.dp),
    )
}
