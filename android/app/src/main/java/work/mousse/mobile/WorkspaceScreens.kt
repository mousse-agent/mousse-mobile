package work.mousse.mobile

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.mousse_mobile_core.MobileWorkspace
import uniffi.mousse_mobile_core.WorkspaceEntry
import uniffi.mousse_mobile_core.WorkspaceException
import uniffi.mousse_mobile_core.WorkspacePreview

@Composable
internal fun WorkspaceHeader(title: String, back: () -> Unit, actions: @Composable () -> Unit = {}) {
    Row(Modifier.fillMaxWidth()) {
        TextButton(onClick = back) { Text("Back") }
        Text(title, Modifier.weight(1f).padding(vertical = 12.dp), style = MaterialTheme.typography.titleMedium)
        actions()
    }
}

@Composable
internal fun WorkspaceFilesScreen(workspace: MobileWorkspace, back: () -> Unit) {
    var path by rememberSaveable { mutableStateOf("") }
    var file by rememberSaveable { mutableStateOf<String?>(null) }
    var retry by remember { mutableStateOf(0) }
    var entries by remember(path) { mutableStateOf<List<WorkspaceEntry>?>(null) }
    var error by remember(path) { mutableStateOf<String?>(null) }

    val goBack = {
        when {
            file != null -> file = null
            path.isNotEmpty() -> path = path.substringBeforeLast('/', "")
            else -> back()
        }
    }
    BackHandler(onBack = goBack)
    Column(Modifier.fillMaxWidth()) {
        WorkspaceHeader(file?.substringAfterLast('/') ?: path.substringAfterLast('/').ifEmpty { "Files" }, goBack)
        val selected = file
        if (selected != null) {
            WorkspaceFile(workspace, selected)
        } else {
            LaunchedEffect(workspace, path, retry) {
                error = null
                try {
                    entries = workspace.files(path)
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (failure: Exception) {
                    error = workspaceMessage(failure, "Couldn’t open this folder.")
                }
            }
            when {
                error != null -> {
                    Text(error.orEmpty(), Modifier.padding(16.dp))
                    TextButton(onClick = { retry++ }) { Text("Try again") }
                }
                entries == null -> Text("Loading files…", Modifier.padding(16.dp))
                entries?.isEmpty() == true -> Text("This folder is empty.", Modifier.padding(16.dp))
                else -> LazyColumn {
                    items(entries.orEmpty(), key = { it.path }) { entry ->
                        TextButton(
                            onClick = { if (entry.directory) path = entry.path else file = entry.path },
                            modifier = Modifier.fillMaxWidth(),
                        ) { Text(if (entry.directory) "${entry.name}/" else entry.name, Modifier.fillMaxWidth()) }
                    }
                }
            }
        }
    }
}

@Composable
private fun WorkspaceFile(workspace: MobileWorkspace, path: String) {
    var content by remember(path) { mutableStateOf<String?>(null) }
    var image by remember(path) { mutableStateOf<Bitmap?>(null) }
    var error by remember(path) { mutableStateOf<String?>(null) }

    LaunchedEffect(workspace, path) {
        try {
            when (val preview = workspace.preview(path)) {
                is WorkspacePreview.Text -> content = preview.content
                is WorkspacePreview.Image -> {
                    image = withContext(Dispatchers.Default) { previewBitmap(preview.bytes) }
                    if (image == null) error = "Couldn’t display this image."
                }
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (failure: Exception) {
            error = workspaceMessage(failure, "Couldn’t open this file.")
        }
    }

    val text = content
    val bitmap = image
    when {
        error != null -> Text(error.orEmpty(), Modifier.padding(16.dp))
        text != null -> SelectionContainer {
            Text(
                text,
                Modifier.verticalScroll(rememberScrollState()).horizontalScroll(rememberScrollState()).padding(12.dp),
                fontFamily = FontFamily.Monospace,
            )
        }
        bitmap != null -> Image(bitmap.asImageBitmap(), path.substringAfterLast('/'), Modifier.fillMaxWidth())
        else -> Text("Opening file…", Modifier.padding(16.dp))
    }
}

private fun previewBitmap(bytes: ByteArray): Bitmap? {
    val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
    if (options.outWidth <= 0 || options.outHeight <= 0) return null
    var sample = 1
    while (maxOf(options.outWidth, options.outHeight) / sample > 2048) sample *= 2
    options.inSampleSize = sample
    options.inJustDecodeBounds = false
    return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
}

internal fun workspaceMessage(error: Exception, fallback: String): String =
    (error as? WorkspaceException.Call)?.detail ?: fallback
