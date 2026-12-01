package work.mousse.mobile

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.mousse_mobile_core.MobileBotMedia
import uniffi.mousse_mobile_core.MobileFileInfo
import uniffi.mousse_mobile_core.MobileImage
import uniffi.mousse_mobile_core.MobileMedia
import uniffi.mousse_mobile_core.MobileMediaKind
import uniffi.mousse_mobile_core.MobileThreadMedia

/**
 * Where a message's pictures and files are read from: a thread or a bot chat on one computer. The core reads them
 * over the paired connection and keeps copies on disk (bounded); this side keeps a few decoded pictures in memory.
 */
internal class MediaReader(
    /** Names the chat in the picture cache: what it is, the computer, and the thread or bot. */
    val scope: List<String>,
    val image: suspend (message: String, item: MobileMedia) -> MobileImage,
    /** A file's size and type, when the computer can send the file. */
    val info: (suspend (MobileMedia) -> MobileFileInfo)? = null,
    /** Reads a file into a file of the app's own, when the computer can send it. */
    val save: (suspend (MobileMedia, String) -> MobileFileInfo)? = null,
)

internal fun threadMediaReader(media: MobileThreadMedia, computer: String, thread: String) =
    MediaReader(listOf("thread", computer, thread), image = { message, item -> media.image(message, item) })

internal fun botMediaReader(media: MobileBotMedia, computer: String, bot: String) =
    MediaReader(
        listOf("bot", computer, bot),
        image = { _, item -> media.image(item) },
        info = { media.info(it) },
        save = { item, to -> media.save(item, to) },
    )

/** Pictures this phone keeps for a message on its way, read from their files. */
internal val localMediaReader = MediaReader(
    listOf("local"),
    image = { _, item ->
        withContext(Dispatchers.IO) {
            val file = item.source?.let(::File)
            val bytes = file?.takeIf { it.isFile && it.length() in 1..(16L shl 20) }?.readBytes()
            MobileImage(bytes ?: ByteArray(0), if (bytes == null) "This phone’s copy is gone" else null)
        }
    },
)

internal fun localPicture(path: String) =
    MobileMedia(MobileMediaKind.PICTURE, "Photo", null, path, null, null, null, null, null)

/** Decoded pictures shown recently: bounded by count and memory. */
internal val pictureCache = object : android.util.LruCache<List<String>, Bitmap>(24 * 1024 * 1024) {
    override fun sizeOf(key: List<String>, value: Bitmap): Int = value.allocationByteCount
}

internal fun cachePicture(key: List<String>, decoded: Bitmap) {
    synchronized(pictureCache) {
        while (pictureCache.snapshot().size >= 16) {
            pictureCache.remove(pictureCache.snapshot().keys.first())
        }
        pictureCache.put(key, decoded)
    }
}

/** A picture decoded at most [max] pixels on its longer side, so a large photo never takes the memory of its full size. */
internal fun decodePicture(bytes: ByteArray, max: Int): Bitmap? {
    val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
    if (options.outWidth <= 0 || options.outHeight <= 0) return null
    var sample = 1
    while (maxOf(options.outWidth, options.outHeight) / sample > max) sample *= 2
    options.inSampleSize = sample
    options.inJustDecodeBounds = false
    return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
}

internal fun thumbnail(bytes: ByteArray): Bitmap? = decodePicture(bytes, 1024)

private fun pictureKey(reader: MediaReader, message: String, item: MobileMedia): List<String> {
    val source = item.source?.let { if (it.length > 256) "${it.length}:${it.hashCode()}" else it }.orEmpty()
    // A bot's file is the same picture in every message that shows it.
    return reader.scope + listOf(if (item.path != null) "" else message, item.index?.toString().orEmpty(), source, item.path.orEmpty())
}

/** A message's pictures and files, in the order the computer gives them. One component for threads and bot chats. */
@Composable
internal fun MessageMedia(items: List<MobileMedia>, reader: MediaReader, message: String, modifier: Modifier = Modifier) {
    if (items.isEmpty()) return
    Column(modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        items.forEach { item ->
            when {
                item.kind == MobileMediaKind.LINK -> LinkChip(item)
                item.kind == MobileMediaKind.FILE -> FileChip(reader, item)
                item.note != null -> MediaNote(MousseIcons.image, item.name.ifBlank { "Picture" }, item.note!!)
                else -> MediaPicture(reader, message, item)
            }
        }
    }
}

/** A picture in a message: a placeholder while it loads, then the picture at its own shape; tap for full screen. */
@Composable
private fun MediaPicture(reader: MediaReader, message: String, item: MobileMedia) {
    val c = Mousse.colors
    val key = pictureKey(reader, message, item)
    var bitmap by remember(key) { mutableStateOf<Bitmap?>(pictureCache.get(key)) }
    var reason by remember(key) { mutableStateOf<String?>(null) }
    var retry by remember(key) { mutableIntStateOf(0) }
    var viewing by remember(key) { mutableStateOf(false) }
    LaunchedEffect(key, retry) {
        if (bitmap != null) return@LaunchedEffect
        reason = null
        val reply = reader.image(message, item)
        if (reply.reason != null) {
            reason = reply.reason
            return@LaunchedEffect
        }
        val decoded = withContext(Dispatchers.Default) { thumbnail(reply.bytes) }
        if (decoded == null) {
            reason = "Can’t be read"
        } else {
            cachePicture(key, decoded)
            bitmap = decoded
        }
    }
    val name = item.name.ifBlank { "Picture" }
    val current = bitmap
    val problem = reason
    when {
        current != null -> {
            val ratio = (current.width.toFloat() / current.height.coerceAtLeast(1)).coerceIn(0.5f, 2.4f)
            Image(
                current.asImageBitmap(), name,
                Modifier.size(if (ratio >= 1f) 260.dp else 260.dp * ratio, if (ratio >= 1f) 260.dp / ratio else 260.dp)
                    .clip(MousseShapes.card)
                    .border(1.dp, c.line, MousseShapes.card)
                    .clickable(role = Role.Image, onClickLabel = "Open picture") { viewing = true },
                contentScale = ContentScale.Crop,
            )
            if (viewing) {
                PictureViewer(current, name, sharper = {
                    val reply = reader.image(message, item)
                    if (reply.reason != null) null else withContext(Dispatchers.Default) { decodePicture(reply.bytes, 2560) }
                }) { viewing = false }
            }
        }
        problem != null -> Row(
            Modifier.widthIn(max = 320.dp).clip(MousseShapes.control).background(c.sunken)
                .clickable(role = Role.Button, onClickLabel = "Try again") { retry++ }.padding(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(MousseIcons.refresh, c.textSecondary, size = 18.dp)
            Spacer(Modifier.width(10.dp))
            Column {
                Text(name, style = Mousse.type.subhead, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text("Can’t load · $problem · Tap to try again", style = Mousse.type.footnote, color = c.textSecondary)
            }
        }
        else -> Box(
            Modifier.size(220.dp, 150.dp).clip(MousseShapes.card).background(c.skeleton)
                .semantics { contentDescription = "Loading picture…" },
            contentAlignment = Alignment.Center,
        ) { Icon(MousseIcons.image, c.textMuted, size = 22.dp) }
    }
}

/** A picture or file the phone can't read: its name and why, so the message still says what was there. */
@Composable
private fun MediaNote(icon: MousseIcon, name: String, note: String) {
    val c = Mousse.colors
    Row(
        Modifier.widthIn(max = 320.dp).clip(MousseShapes.control).background(c.sunken).padding(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, c.textSecondary, size = 18.dp)
        Spacer(Modifier.width(10.dp))
        Column {
            Text(name, style = Mousse.type.subhead, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(note, style = Mousse.type.footnote, color = c.textSecondary)
        }
    }
}

/** A web picture: never loaded by itself (that tells its server who read the chat), so it opens in the browser. */
@Composable
private fun LinkChip(item: MobileMedia) {
    val c = Mousse.colors
    val uri = LocalUriHandler.current
    val url = item.url ?: return
    val host = Uri.parse(url).host.orEmpty()
    Row(
        Modifier.widthIn(max = 320.dp).clip(MousseShapes.control).background(c.sunken)
            .clickable(role = Role.Button, onClickLabel = "Open in browser") { runCatching { uri.openUri(url) } }
            .padding(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(MousseIcons.link, c.accentText, size = 18.dp)
        Spacer(Modifier.width(10.dp))
        Column {
            Text(item.name.ifBlank { host }, style = Mousse.type.subhead, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text("Web picture · $host · Opens in your browser", style = Mousse.type.footnote, color = c.textSecondary,
                maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** A file: its name, type and size, with Save when the computer can send it. */
@Composable
private fun FileChip(reader: MediaReader, item: MobileMedia) {
    val c = Mousse.colors
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val canSave = item.note == null && item.path != null && reader.save != null
    var info by remember(item) { mutableStateOf<MobileFileInfo?>(null) }
    var status by remember(item) { mutableStateOf<String?>(null) }
    LaunchedEffect(item) {
        if (canSave) info = reader.info?.invoke(item)
    }
    val mime = info?.mime?.takeIf { it.isNotEmpty() } ?: item.mime
    val size = info?.takeIf { it.reason == null }?.size ?: item.size
    val saver = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument(mime ?: "application/octet-stream")) { target ->
        if (target != null) scope.launch {
            status = "Saving…"
            status = saveFile(context, reader, item, target)
        }
    }
    val detail = listOfNotNull(fileType(item.name, mime), size?.let { fileSize(it.toLong()) }).joinToString(" · ")
    val line = status ?: item.note ?: info?.reason ?: detail
    Row(
        Modifier.widthIn(max = 320.dp).clip(MousseShapes.control).background(c.sunken)
            .then(if (canSave && status != "Saving…") Modifier.clickable(role = Role.Button, onClickLabel = "Save") { saver.launch(item.name) } else Modifier)
            .padding(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(MousseIcons.file, c.textSecondary, size = 18.dp)
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f, fill = false)) {
            Text(item.name, style = Mousse.type.subhead, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(line, style = Mousse.type.footnote, color = c.textSecondary, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        if (canSave) {
            Spacer(Modifier.width(10.dp))
            if (status == "Saving…") Spinner(16.dp, c.accent) else Icon(MousseIcons.arrowDown, c.accentText, size = 18.dp)
        }
    }
}

private suspend fun saveFile(context: Context, reader: MediaReader, item: MobileMedia, target: Uri): String =
    withContext(Dispatchers.IO) {
        val folder = File(context.cacheDir, "exports").apply { mkdirs() }
        val temp = File.createTempFile("file", ".part", folder)
        try {
            val result = reader.save?.invoke(item, temp.path) ?: return@withContext "Open it on your computer"
            result.reason?.let { return@withContext it }
            context.contentResolver.openOutputStream(target)?.use { out -> temp.inputStream().use { it.copyTo(out) } }
                ?: return@withContext "Couldn’t save it on this phone"
            "Saved · ${fileSize(result.size.toLong())}"
        } catch (_: Exception) {
            "Couldn’t save it on this phone"
        } finally {
            temp.delete()
        }
    }

/** What kind of file it is, in a word: its extension, else its type. */
internal fun fileType(name: String, mime: String?): String? {
    val extension = name.substringAfterLast('.', "").takeIf { it.length in 1..5 && it.all(Char::isLetterOrDigit) }
    if (extension != null) return extension.uppercase()
    return mime?.substringAfter('/')?.takeIf { it.isNotBlank() && it != "octet-stream" }?.uppercase()
}
