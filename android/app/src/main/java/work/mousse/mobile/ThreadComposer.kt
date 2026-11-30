package work.mousse.mobile

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.mousse_mobile_core.MobileComposer
import uniffi.mousse_mobile_core.MobileConversation
import uniffi.mousse_mobile_core.MobileMedia
import uniffi.mousse_mobile_core.MobileOutgoing
import uniffi.mousse_mobile_core.MobileOutgoingStatus
import uniffi.mousse_mobile_core.MobilePhoto
import uniffi.mousse_mobile_core.MobileThreadActions
import uniffi.mousse_mobile_core.MobileThreadMedia
import uniffi.mousse_mobile_core.setSendTracing
import uniffi.mousse_mobile_core.slashQuery
import uniffi.mousse_mobile_core.visibleOutgoing

private const val remoteFilesRefusal = "Files can't be attached to threads on another computer yet."

/**
 * Desktop's composer on a phone: one raised, rounded field that grows with the text, the attach and send buttons
 * inside it, and the send button turning into Stop while a turn runs. It sits directly on the keyboard.
 * Below the field sit the thread's model, effort and access when the computer offers them.
 */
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
    newThread: (() -> Unit)? = null,
) {
    val c = Mousse.colors
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var field by remember(composer) { mutableStateOf(TextFieldValue("")) }
    val text = field.text
    val commands = if (controls != null && settings != null) rememberComposerCommands(controls, computer, newThread != null) else null
    val focus = remember { FocusRequester() }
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
            containerColor = c.elevated,
            title = { Text("Discard pending message?", style = Mousse.type.headline, color = c.text) },
            text = { Text("The computer may already have received this message.", style = Mousse.type.callout, color = c.textSecondary) },
            confirmButton = {
                TextButton(onClick = {
                    if (composer.discardPending()) {
                        pending = false
                        notice = null
                        field = TextFieldValue("")
                        photos.forEach { File(it.path).delete() }
                        photos = emptyList()
                    }
                    discarding = false
                }) { Text("Discard", style = Mousse.type.subhead, color = c.danger) }
            },
            dismissButton = { TextButton(onClick = { discarding = false }) { Text("Cancel", style = Mousse.type.subhead, color = c.text) } },
        )
    }
    val locked = !enabled || pending || sending
    val stopping = working && controls != null && runId != null && !pending && text.isBlank() && photos.isEmpty()
    val canSteer = working && controls != null && runId != null && !pending && photos.isEmpty() && text.isNotBlank() &&
        commands?.command(text) == null
    // As on desktop, a picked skill needs words to go with it.
    val words = commands?.skillIn(text)?.second ?: text
    val ready = enabled && !savingSettings && !sending && (pending || words.isNotBlank() || photos.isNotEmpty())

    fun steer(draft: String = text) {
        val run = runId ?: return
        sending = true
        notice = null
        scope.launch {
            try {
                val failure = controls?.steer(run, draft)
                notice = failure?.reason
                if (failure == null) field = TextFieldValue("")
            } finally {
                sending = false
            }
        }
    }

    fun stop() {
        val run = runId ?: return
        sending = true
        scope.launch {
            try {
                notice = controls?.stopTurn(run)?.reason
            } finally {
                sending = false
            }
        }
    }

    /**
     * Runs a `/command` the thread's computer offers, as desktop's window does, instead of sending it: typed in full
     * ([message]) or picked from the list ([picked]). Returns what to send instead: null when the command was handled,
     * the text after `/steer` when no turn runs, and [message] itself for anything that is not a command.
     */
    fun runCommand(message: String, picked: String? = null): String? {
        val found = if (picked != null) null else commands?.command(message)
        val name = picked ?: found?.item?.name ?: return message
        val rest = found?.argument.orEmpty()
        val running = working && runId != null && controls != null
        when (name) {
            "stop" -> if (running) stop() else notice = "Nothing is running."
            "new" -> newThread?.invoke()
            "skills" -> return null
            "steer" -> {
                if (rest.isBlank()) notice = "Type what to tell the agent after /steer."
                else if (running) steer(rest)
                // With no turn running, desktop sends the text as an ordinary message.
                else return rest
                return null
            }
            else -> return message
        }
        // A typed command is used up; a draft the list was opened over stays.
        if (picked == null || slashQuery(message) != null) field = TextFieldValue("")
        return null
    }

    fun send() {
        val message = if (pending || photos.isNotEmpty()) text else runCommand(text) ?: return
        // A picked skill is written `@name`; it goes with the message as its skill, as on desktop.
        val skill = if (pending) null else commands?.skillIn(message)
        sending = true
        notice = null
        setSendTracing(android.util.Log.isLoggable("MousseSend", android.util.Log.DEBUG))
        sendTrace("tap")
        scope.launch {
            try {
                val result = when {
                    pending -> composer.retry()
                    skill != null -> composer.sendWithSkill(skill.second, photos, skill.first)
                    else -> composer.send(message, photos)
                }
                pending = composer.hasPending()
                sendTrace("finished")
                val failure = result.failure
                notice = result.reason ?: failure?.label
                if (failure == null) {
                    field = TextFieldValue("")
                    photos.forEach { File(it.path).delete() }
                    photos = emptyList()
                }
            } finally {
                sending = false
            }
        }
    }

    Column(
        Modifier.fillMaxWidth()
            .windowInsetsPadding(WindowInsets.ime.union(WindowInsets.navigationBars).only(WindowInsetsSides.Bottom))
            .padding(start = MousseTokens.space3, end = MousseTokens.space3, top = 6.dp, bottom = MousseTokens.space2),
    ) {
        notice?.let {
            Text(it, style = Mousse.type.footnote, color = c.danger, modifier = Modifier.padding(start = 6.dp, bottom = 6.dp))
        }
        if (enabled && pending && !sending) {
            Row(Modifier.fillMaxWidth().padding(bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(MousseIcons.alert, c.warning, size = 16.dp)
                Spacer(Modifier.width(6.dp))
                Text("Not sent yet", style = Mousse.type.footnote, color = c.textSecondary, modifier = Modifier.weight(1f))
                TextButton(onClick = { discarding = true }) {
                    Text("Discard pending message", style = Mousse.type.footnote, color = c.danger)
                }
            }
        }
        if (commands != null && enabled && !pending) {
            ComposerCommandList(
                commands, field,
                onAction = { action ->
                    when (action) {
                        is ComposerCommandAction.Edit -> {
                            field = action.value
                            focus.requestFocus()
                        }
                        is ComposerCommandAction.Run -> runCommand(text, action.name)
                    }
                },
                onHintDismiss = { field = it },
            )
        }
        // Desktop's agent chat composer: focusing it runs the rim glint once from 30% to the middle, then it rests there.
        val glint = remember { Animatable(0.5f) }
        val still = Mousse.still
        Column(
            Modifier.fillMaxWidth()
                .lit(MousseShapes.composer, c.raised, LitKind.Composer, glint.asState())
                .clip(MousseShapes.composer)
                .onFocusChanged { focus ->
                    if (focus.hasFocus && !still) scope.launch {
                        glint.snapTo(0.3f)
                        glint.animateTo(0.5f, tween(640, easing = FastOutSlowInEasing))
                    }
                },
        ) {
            if (photos.isNotEmpty()) {
                Row(
                    Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(start = 10.dp, end = 10.dp, top = 10.dp),
                    horizontalArrangement = Arrangement.spacedBy(MousseTokens.space2),
                ) {
                    for (photo in photos) PhotoChip(photo, removable = !locked) {
                        File(photo.path).delete()
                        photos = photos.filterNot { it.path == photo.path }
                    }
                }
            }
            Row(Modifier.fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.Bottom) {
                if (photoLimit > 0) {
                    IconButton(MousseIcons.image, "Attach photos", { pick.launch("image/*") },
                        enabled = !locked && photos.size < photoLimit)
                } else {
                    Spacer(Modifier.width(MousseTokens.space3))
                }
                BasicTextField(
                    value = field,
                    onValueChange = {
                        if (it.text != field.text) commands?.typed()
                        field = it
                    },
                    enabled = !locked,
                    textStyle = Mousse.type.body.copy(color = c.text),
                    cursorBrush = SolidColor(c.accent),
                    maxLines = 6,
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                    modifier = Modifier.weight(1f).heightIn(min = MousseTokens.touch).focusRequester(focus)
                        .semantics { contentDescription = "Message" },
                    decorationBox = { inner ->
                        Box(Modifier.padding(vertical = 12.dp), contentAlignment = Alignment.CenterStart) {
                            if (text.isEmpty()) Text("Message", style = Mousse.type.body, color = c.placeholder, maxLines = 1)
                            inner()
                        }
                    },
                )
                if (canSteer) {
                    Box(Modifier.heightIn(min = MousseTokens.touch), contentAlignment = Alignment.Center) {
                        Text(
                            "Steer",
                            style = Mousse.type.subhead,
                            color = if (savingSettings || sending) c.textMuted else c.accentText,
                            modifier = Modifier.clip(MousseShapes.pill).background(c.accentTint)
                                .clickable(enabled = !savingSettings && !sending, role = Role.Button) { steer() }
                                .padding(horizontal = 12.dp, vertical = 7.dp),
                        )
                    }
                }
                SendButton(
                    kind = when {
                        pending -> SendKind.Retry
                        stopping -> SendKind.Stop
                        working -> SendKind.Queue
                        else -> SendKind.Send
                    },
                    ready = if (stopping) !sending else ready,
                    busy = sending,
                ) { if (stopping) stop() else send() }
            }
            if (controls != null && settings != null) {
                // Typing in landscape leaves only a strip above the keyboard, so these fold away. They fold by size and
                // stay composed, so a sheet they opened keeps its search field's focus.
                val folded = typingInLandscape()
                Box(if (folded) Modifier.height(0.dp).clipToBounds().clearAndSetSemantics { } else Modifier) {
                    ComposerSettings(controls, settings, computer, enabled && !sending && !pending, savingSettings, { savingSettings = it }) {
                        if (commands != null) {
                            ComposerListButton(MousseIcons.slash, "Commands and skills", commands.browsing != null,
                                { commands.toggleBrowsing() }, enabled = enabled && !sending && !pending)
                        }
                    }
                }
            }
        }
    }
}

private enum class SendKind(val label: String) { Send("Send"), Queue("Queue message"), Retry("Retry"), Stop("Stop") }

/**
 * Desktop's round send button. Empty, it is a quiet neutral circle; once there is something to send it is the accent
 * gradient lit like desktop's (a sheen from the top, a light top edge, a dark bottom edge and a soft accent glow). Stop
 * is a neutral circle with the text colour's square.
 */
@Composable
private fun SendButton(kind: SendKind, ready: Boolean, busy: Boolean, onClick: () -> Unit) {
    val c = Mousse.colors
    val filled = ready && kind != SendKind.Stop
    val gradient = sendBrush()
    Box(
        Modifier.size(MousseTokens.touch)
            .clip(CircleShape)
            .clickable(enabled = ready && !busy, role = Role.Button, onClickLabel = kind.label, onClick = onClick)
            .semantics { contentDescription = kind.label },
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier.size(MousseTokens.sendButton)
                .then(
                    if (filled) Modifier.shadow(6.dp, CircleShape, ambientColor = c.sendGlow, spotColor = c.sendGlow)
                        .drawBehind {
                            drawCircle(gradient)
                            drawCircle(Brush.verticalGradient(0f to c.sendSheen, 0.24f to c.sendSheenMid, 0.52f to Color.Transparent))
                            val edge = 1.dp.toPx()
                            // The inset light along the top and the shade along the bottom (--ui-specular-accent).
                            drawArc(c.sendEdgeTop, 200f, 140f, false, Offset(edge / 2, edge / 2),
                                Size(size.width - edge, size.height - edge), style = Stroke(edge))
                            drawArc(c.sendEdgeBottom, 20f, 140f, false, Offset(edge / 2, edge / 2),
                                Size(size.width - edge, size.height - edge), style = Stroke(edge))
                        }
                    else Modifier.clip(CircleShape).background(c.pressed),
                ),
            contentAlignment = Alignment.Center,
        ) {
            when {
                busy -> Spinner(16.dp, if (filled) c.onAccent else c.textSecondary)
                else -> Icon(
                    when (kind) {
                        SendKind.Stop -> MousseIcons.stop
                        SendKind.Retry -> MousseIcons.refresh
                        else -> MousseIcons.send
                    },
                    when {
                        filled -> c.onAccent
                        kind == SendKind.Stop -> c.text
                        else -> c.textMuted.fade(if (ready) 1f else 0.7f)
                    },
                    size = 19.dp, weight = 2.2f,
                )
            }
        }
    }
}

@Composable
private fun PhotoChip(photo: MobilePhoto, removable: Boolean, remove: () -> Unit) {
    val c = Mousse.colors
    var preview by remember(photo.path) { mutableStateOf<Bitmap?>(null) }
    LaunchedEffect(photo.path) {
        preview = withContext(Dispatchers.IO) { decodeSampled(photo.path, 192) }
    }
    Box(Modifier.size(64.dp)) {
        Box(Modifier.padding(top = 6.dp, end = 6.dp).size(58.dp).clip(MousseShapes.control).background(c.sunken)
            .semantics { contentDescription = photo.name }) {
            preview?.let { Image(it.asImageBitmap(), null, Modifier.size(58.dp), contentScale = ContentScale.Crop) }
        }
        if (removable) {
            Box(
                Modifier.align(Alignment.TopEnd).size(24.dp).clip(CircleShape).background(c.elevated)
                    .border(1.dp, c.lineStrong, CircleShape)
                    .clickable(role = Role.Button, onClickLabel = "Remove ${photo.name}", onClick = remove)
                    .semantics { contentDescription = "Remove ${photo.name}" },
                contentAlignment = Alignment.Center,
            ) { Icon(MousseIcons.close, c.text, size = 13.dp, weight = 2.4f) }
        }
    }
}

private fun decodeSampled(path: String, target: Int): Bitmap? {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(path, bounds)
    if (bounds.outWidth <= 0) return null
    var sample = 1
    while (minOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= target) sample *= 2
    return BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample })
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

/** A message on its way: your bubble at once, with Sending…, Sent or Failed to send under it. */
@Composable
internal fun OutgoingMessage(row: MobileOutgoing, ownerTint: Boolean = false) {
    LaunchedEffect(row.id) { sendTrace("outbox row composed") }
    val c = Mousse.colors
    Column(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4, vertical = 6.dp), horizontalAlignment = Alignment.End) {
        Column(
            Modifier.widthIn(max = 520.dp).fillMaxWidth(0.86f).wrapEnd()
                .clip(if (ownerTint) OwnerBubbleShape else MousseShapes.bubble)
                .background(if (ownerTint) c.ownerBubble else c.bubble)
                .padding(horizontal = 14.dp, vertical = 10.dp),
        ) {
            if (row.text.isNotEmpty()) Text(row.text, style = Mousse.type.body, color = c.text)
            if (row.photos > 0u) Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = if (row.text.isNotEmpty()) 6.dp else 0.dp)) {
                Icon(MousseIcons.image, c.textSecondary, size = 16.dp)
                Spacer(Modifier.width(6.dp))
                Text(if (row.photos == 1u) "Photo" else "${row.photos} photos", style = Mousse.type.footnote, color = c.textSecondary)
            }
        }
        Row(Modifier.padding(top = 4.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            when (row.status) {
                MobileOutgoingStatus.SENDING -> {
                    Spinner(10.dp, c.textMuted)
                    Spacer(Modifier.width(5.dp))
                    Text("Sending…", style = Mousse.type.caption, color = c.textMuted)
                }
                MobileOutgoingStatus.SENT -> {
                    Icon(MousseIcons.check, c.textMuted, size = 12.dp, weight = 2.4f)
                    Spacer(Modifier.width(4.dp))
                    Text("Sent", style = Mousse.type.caption, color = c.textMuted)
                }
                MobileOutgoingStatus.FAILED -> {
                    Icon(MousseIcons.alert, c.danger, size = 12.dp, weight = 2.2f)
                    Spacer(Modifier.width(4.dp))
                    Text("Failed to send", style = Mousse.type.caption, color = c.danger)
                }
            }
        }
    }
}

/** Right-aligns a bubble that is narrower than its row. */
internal fun Modifier.wrapEnd(): Modifier = this.wrapContentWidth(Alignment.End)

internal val OwnerBubbleShape = androidx.compose.foundation.shape.RoundedCornerShape(18.dp, 18.dp, 5.dp, 18.dp)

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

/** A picture in the transcript: a rounded thumbnail that opens full screen. */
@Composable
internal fun ThreadPicture(media: MobileThreadMedia, owner: String, thread: String, message: String, item: MobileMedia, open: (Bitmap, String) -> Unit) {
    val c = Mousse.colors
    if (item.index == null && item.source == null) {
        Row(Modifier.clip(MousseShapes.control).background(c.sunken).padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(MousseIcons.file, c.textSecondary, size = 18.dp)
            Spacer(Modifier.width(8.dp))
            Column {
                Text(item.name, style = Mousse.type.subhead, color = c.text)
                Text("Open this on the computer.", style = Mousse.type.footnote, color = c.textSecondary)
            }
        }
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
    val name = item.name.ifBlank { "Picture" }
    when {
        current != null -> {
            val ratio = (current.width.toFloat() / current.height.coerceAtLeast(1)).coerceIn(0.5f, 2.4f)
            Image(
                current.asImageBitmap(), name,
                Modifier.size(if (ratio >= 1f) 260.dp else 260.dp * ratio, if (ratio >= 1f) 260.dp / ratio else 260.dp).clip(MousseShapes.card)
                    .border(1.dp, c.line, MousseShapes.card)
                    .clickable(role = Role.Image, onClickLabel = "Open picture") { open(current, name) },
                contentScale = ContentScale.Crop,
            )
        }
        problem != null -> Row(
            Modifier.clip(MousseShapes.control).background(c.sunken).clickable(role = Role.Button) { retry++ }.padding(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(MousseIcons.refresh, c.textSecondary, size = 16.dp)
            Spacer(Modifier.width(8.dp))
            Text("Picture can’t load · $problem", style = Mousse.type.footnote, color = c.textSecondary)
        }
        else -> Box(Modifier.size(180.dp, 120.dp).clip(MousseShapes.card).background(c.skeleton)
            .semantics { contentDescription = "Loading picture…" })
    }
}
