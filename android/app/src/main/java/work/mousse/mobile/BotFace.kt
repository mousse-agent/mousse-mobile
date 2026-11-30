package work.mousse.mobile

import android.graphics.Bitmap
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.mousse_mobile_core.MobileBotRow
import uniffi.mousse_mobile_core.MobileBots

/**
 * A bot's face from its row: the library's [FaceView] with the row's layers, look and picture. A face picture the
 * desktop drew of the look is replaced by the live drawing; any other `face.png` wins and moves as a whole.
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
    // The state comes from the layers; "idle" is only used when the row has none.
    val look = remember(row.appearance) { FaceLook.parse(row.appearance, "idle") }
    FaceView(
        row.faceLayers, look, size, modifier,
        picture = picture, pictureIsLook = row.faceDrawn, seed = row.id.hashCode(),
        label = label, motion = motion, happy = happy,
    )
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
