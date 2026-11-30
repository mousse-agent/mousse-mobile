package work.mousse.mobile

import androidx.compose.foundation.background

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.content.Context
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.mousse_mobile_core.MobileConversation
import uniffi.mousse_mobile_core.MobileComposer
import uniffi.mousse_mobile_core.MobileMedia
import uniffi.mousse_mobile_core.MobilePhoto
import uniffi.mousse_mobile_core.MobileOutgoing
import uniffi.mousse_mobile_core.MobileOutgoingStatus
import uniffi.mousse_mobile_core.visibleOutgoing
import uniffi.mousse_mobile_core.setSendTracing
import uniffi.mousse_mobile_core.MobileThreadActions
import uniffi.mousse_mobile_core.MobileThreadMedia

private const val remoteFilesRefusal = "Files can't be attached to threads on another computer yet."

@Composable
internal fun ThreadComposer(
    composer: MobileComposer,
    working: Boolean,
    controls: MobileThreadActions? = null,
    runId: String? = null,
    enabled: Boolean = true,
    photoLimit: Int = 16,
    settings: MobileConversation? = null,
    computer: String = "",
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var text by remember(composer) { mutableStateOf("") }
    var photos by remember(composer) { mutableStateOf(emptyList<MobilePhoto>()) }
    var pending by remember(composer) { mutableStateOf(composer.hasPending()) }
    var savingSettings by remember(composer) { mutableStateOf(false) }
    var sending by remember(composer) { mutableStateOf(false) }
    var notice by remember(composer) { mutableStateOf<String?>(null) }
    var discarding by remember(composer) { mutableStateOf(false) }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.GetMultipleContents()) { items ->
        if (!enabled || photoLimit == 0) return@rememberLauncherForActivityResult
        scope.launch {
            val results = withContext(Dispatchers.IO) {
                items.take((photoLimit - photos.size).coerceAtLeast(0)).map { copyPhoto(context, it) }
            }
            photos = photos + results.mapNotNull { it.first }
            notice = results.firstNotNullOfOrNull { it.second }
        }
    }
    if (discarding) {
        AlertDialog(
            onDismissRequest = { discarding = false },
            title = { Text("Discard pending message?") },
            text = { Text("The computer may already have received this message.") },
            confirmButton = {
                TextButton(onClick = {
                    if (composer.discardPending()) {
                        pending = false
                        notice = null
                        text = ""
                        photos.forEach { File(it.path).delete() }
                        photos = emptyList()
                    }
                    discarding = false
                }) { Text("Discard") }
            },
            dismissButton = { TextButton(onClick = { discarding = false }) { Text("Cancel") } },
        )
    }
    Column(Modifier.fillMaxWidth().padding(horizontal = MousseSpacing.small)
        .background(MaterialTheme.colorScheme.surfaceContainer, MousseSpacing.bubble)
        .padding(MousseSpacing.small)) {
        if (controls != null && settings != null) {
            ComposerSettings(controls, settings, computer, enabled && !sending && !pending, savingSettings) {
                savingSettings = it
            }
        }
        notice?.let { Text(it) }
        if (enabled && pending && !sending) {
            TextButton(onClick = { discarding = true }) { Text("Discard pending message") }
        }
        for (photo in photos) {
            TextButton(enabled = enabled && !pending && !sending, onClick = {
                File(photo.path).delete()
                photos = photos.filterNot { it.path == photo.path }
            }) { Text("Remove ${photo.name}") }
        }
        OutlinedTextField(
            value = text,
            onValueChange = { text = it },
            label = { Text("Message") },
            enabled = enabled && !pending && !sending,
            modifier = Modifier.fillMaxWidth(),
            maxLines = 4,
        )
        Row {
            if (photoLimit > 0) TextButton(enabled = enabled && !pending && !sending && photos.size < photoLimit, onClick = { pick.launch("image/*") }) {
                Text("Attach photos")
            }
            Button(enabled = enabled && !savingSettings && !sending && (pending || text.isNotBlank() || photos.isNotEmpty()), onClick = {
                sending = true
                notice = null
                setSendTracing(android.util.Log.isLoggable("MousseSend", android.util.Log.DEBUG))
                sendTrace("tap")
                scope.launch {
                    try {
                        val result = if (pending) composer.retry() else composer.send(text, photos)
                        pending = composer.hasPending()
                        sendTrace("finished")
                        val failure = result.failure
                        notice = result.reason ?: failure?.label ?: "Sent"
                        if (failure == null) {
                            text = ""
                            photos.forEach { File(it.path).delete() }
                            photos = emptyList()
                        }
                    } finally {
                        sending = false
                    }
                }
            }) {
                Text(if (sending) "Sending…" else if (pending) "Retry" else if (working) "Queue message" else "Send")
            }
        }
        if (working && controls != null && runId != null && !pending && photos.isEmpty()) {
            TextButton(enabled = !savingSettings && !sending && text.isNotBlank(), onClick = {
                sending = true
                notice = null
                val draft = text
                scope.launch {
                    try {
                        val failure = controls.steer(runId, draft)
                        notice = failure?.reason
                        if (failure == null) text = ""
                    } finally {
                        sending = false
                    }
                }
            }) { Text("Steer") }
        }
    }
}

@Composable
internal fun rememberOutgoing(composer: MobileComposer?, confirmed: List<String>): List<MobileOutgoing> {
    var outbox by remember(composer) { mutableStateOf(composer?.currentOutbox()) }
    LaunchedEffect(composer) {
        if (composer == null) return@LaunchedEffect
        var next = composer.currentOutbox()
        while (true) {
            outbox = next
            next = composer.nextOutbox(next.revision)
        }
    }
    val observed = outbox ?: return emptyList()
    val current = composer?.currentOutbox()?.takeIf { it.revision > observed.revision } ?: observed
    val visible = remember(current.revision, confirmed, composer) {
        visibleOutgoing(current.rows, confirmed)
    }
    LaunchedEffect(composer, current.revision, confirmed) {
        composer?.confirmOutgoing(confirmed)
    }
    return visible
}

internal fun sendTrace(stage: String) {
    if (android.util.Log.isLoggable("MousseSend", android.util.Log.DEBUG)) {
        android.util.Log.d("MousseSend", stage)
    }
}

@Composable
internal fun OutgoingMessage(row: MobileOutgoing) {
    LaunchedEffect(row.id) { sendTrace("outbox row composed") }
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)) {
        Text(when (row.status) {
            MobileOutgoingStatus.SENDING -> "You · Sending…"
            MobileOutgoingStatus.SENT -> "You · Sent"
            MobileOutgoingStatus.FAILED -> "You · Failed to send"
        }, style = androidx.compose.material3.MaterialTheme.typography.labelSmall)
        if (row.text.isNotEmpty()) Text(row.text)
        if (row.photos == 1u) Text("Photo")
        if (row.photos > 1u) Text("${row.photos} photos")
    }
}

private fun copyPhoto(context: Context, uri: Uri): Pair<MobilePhoto?, String?> {
    val resolver = context.contentResolver
    val mime = resolver.getType(uri)
    if (mime != null && !mime.startsWith("image/")) return null to remoteFilesRefusal
    val name = resolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)
        ?.use { cursor -> if (cursor.moveToFirst()) cursor.getString(0) else null } ?: "Photo"
    val file = File.createTempFile("picked-photo-", ".image", context.cacheDir)
    return try {
        requireNotNull(resolver.openInputStream(uri)).use { input ->
            file.outputStream().use { output ->
                val buffer = ByteArray(24 * 1024)
                var bytes = 0
                while (true) {
                    val count = input.read(buffer)
                    if (count < 0) break
                    bytes += count
                    if (bytes > 8 * 1024 * 1024) throw java.io.IOException("too large")
                    output.write(buffer, 0, count)
                }
            }
        }
        MobilePhoto(file.path, name) to null
    } catch (_: java.io.IOException) {
        file.delete()
        null to "That is too large to send to another computer."
    } catch (_: IllegalArgumentException) {
        file.delete()
        null to "That photo couldn’t be opened."
    }
}

internal val pictureCache = object : android.util.LruCache<List<String>, Bitmap>(24 * 1024 * 1024) {
    override fun sizeOf(key: List<String>, value: Bitmap): Int = value.allocationByteCount
}

@Composable
internal fun ThreadPicture(media: MobileThreadMedia, owner: String, thread: String, message: String, item: MobileMedia) {
    if (item.index == null && item.source == null) {
        Text(item.name)
        Text("Open this on the computer.")
        return
    }
    val key = listOf(owner, thread, message, item.index?.toString().orEmpty(), item.source.orEmpty())
    var bitmap by remember(key) { mutableStateOf<Bitmap?>(pictureCache.get(key)) }
    var reason by remember(key) { mutableStateOf<String?>(null) }
    var retry by remember(key) { mutableStateOf(0) }
    LaunchedEffect(key, retry) {
        if (bitmap != null) return@LaunchedEffect
        reason = null
        val reply = media.image(message, item)
        reason = reply.reason
        if (reason != null) return@LaunchedEffect
        val decoded = withContext(Dispatchers.Default) { thumbnail(reply.bytes) }
        if (decoded == null) {
            reason = "Can’t be read"
        } else {
            cachePicture(key, decoded)
            bitmap = decoded
        }
    }
    val current = bitmap
    val problem = reason
    when {
        current != null -> Image(current.asImageBitmap(), item.name.ifBlank { "Picture" }, Modifier.fillMaxWidth().heightIn(max = 360.dp))
        problem != null -> TextButton(onClick = { retry++ }) { Text("Picture can’t load · $problem") }
        else -> Text("Loading picture…")
    }
}

internal fun cachePicture(key: List<String>, decoded: Bitmap) {
    synchronized(pictureCache) {
        while (pictureCache.snapshot().size >= 16) {
            pictureCache.remove(pictureCache.snapshot().keys.first())
        }
        pictureCache.put(key, decoded)
    }
}

internal fun thumbnail(bytes: ByteArray): Bitmap? {
    val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
    if (options.outWidth <= 0 || options.outHeight <= 0) return null
    var sample = 1
    while (maxOf(options.outWidth, options.outHeight) / sample > 1024) sample *= 2
    options.inSampleSize = sample
    options.inJustDecodeBounds = false
    return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
}
