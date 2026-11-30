package work.mousse.mobile

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.mousse_mobile_core.MobileWorkspace
import uniffi.mousse_mobile_core.WorkspaceEntry
import uniffi.mousse_mobile_core.WorkspaceException
import uniffi.mousse_mobile_core.WorkspacePreview

@Composable
internal fun WorkspaceFilesScreen(workspace: MobileWorkspace, back: () -> Unit) {
    var path by rememberSaveable { mutableStateOf("") }
    var file by rememberSaveable { mutableStateOf<String?>(null) }
    var retry by remember { mutableStateOf(0) }
    var entries by remember(path) { mutableStateOf<List<WorkspaceEntry>?>(null) }
    var error by remember(path) { mutableStateOf<String?>(null) }
    val c = Mousse.colors

    val goBack = {
        when {
            file != null -> file = null
            path.isNotEmpty() -> path = path.substringBeforeLast('/', "")
            else -> back()
        }
    }
    BackHandler(onBack = goBack)
    val selected = file
    Screen {
        DetailBar(
            selected?.substringAfterLast('/') ?: path.substringAfterLast('/').ifEmpty { "Files" },
            goBack,
            subtitle = (selected ?: path).takeIf { it.contains('/') }?.let { shown ->
                { Text(shown.substringBeforeLast('/'), style = Mousse.type.caption, color = c.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis) }
            },
        )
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
            LazyColumn(Modifier.fillMaxSize(), contentPadding = listPadding()) {
                when {
                    error != null -> item {
                        StateView(MousseIcons.folder, error.orEmpty(), tone = Tone.Danger, action = "Try again", onAction = { retry++ })
                    }
                    entries == null -> item { SkeletonRows(8) }
                    entries?.isEmpty() == true -> item { StateView(MousseIcons.folder, "This folder is empty.") }
                    else -> {
                        item { Spacer(Modifier.padding(top = 4.dp)) }
                        cardItems(entries.orEmpty(), key = { it.path }) { entry ->
                            ListRow(
                                entry.name,
                                onClick = { if (entry.directory) path = entry.path else file = entry.path },
                                leading = {
                                    IconTile(if (entry.directory) MousseIcons.folder else MousseIcons.file,
                                        if (entry.directory) c.accentText else c.textSecondary, size = 32.dp)
                                },
                                trailing = if (entry.directory) ({ Chevron() }) else null,
                                titleStyle = Mousse.type.callout,
                                padding = PaddingValues(horizontal = 14.dp, vertical = 6.dp),
                                modifier = Modifier,
                            )
                        }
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
    var viewing by remember(path) { mutableStateOf(false) }
    val c = Mousse.colors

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
    val name = path.substringAfterLast('/')
    when {
        error != null -> StateView(MousseIcons.file, error.orEmpty(), tone = Tone.Danger)
        text != null -> {
            val lines = remember(text) { text.lineSequence().toList() }
            val gutter = lines.size.toString().length
            SelectionContainer {
                LazyColumn(Modifier.fillMaxSize().background(c.sunken), contentPadding = listPadding()) {
                    itemsIndexed(lines) { index, line ->
                        Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp)) {
                            Text((index + 1).toString().padStart(gutter), style = Mousse.type.codeSmall, color = c.textMuted.fade(0.7f),
                                textAlign = TextAlign.End, modifier = Modifier.padding(top = 2.dp))
                            Spacer(Modifier.width(12.dp))
                            Text(line.ifEmpty { " " }, style = Mousse.type.code, color = c.text)
                        }
                    }
                }
            }
        }
        bitmap != null -> Box(Modifier.fillMaxSize().padding(16.dp), contentAlignment = Alignment.Center) {
            Image(bitmap.asImageBitmap(), name,
                Modifier.fillMaxSize().clickable(role = Role.Image, onClickLabel = "Open picture") { viewing = true },
                contentScale = ContentScale.Fit)
        }
        else -> SkeletonRows(10, leading = false)
    }
    if (viewing && bitmap != null) PictureViewer(bitmap, name) { viewing = false }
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
