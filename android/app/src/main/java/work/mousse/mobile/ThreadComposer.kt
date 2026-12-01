package work.mousse.mobile

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.activity.compose.BackHandler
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
import androidx.compose.foundation.layout.navigationBarsPadding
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
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.MutableIntState
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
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
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.mousse_mobile_core.MobileComposer
import uniffi.mousse_mobile_core.MobileConversation
import uniffi.mousse_mobile_core.MobileFile
import uniffi.mousse_mobile_core.MobileFilePolicy
import uniffi.mousse_mobile_core.MobileMedia
import uniffi.mousse_mobile_core.MobileOutgoing
import uniffi.mousse_mobile_core.MobileOutgoingStatus
import uniffi.mousse_mobile_core.MobilePhoto
import uniffi.mousse_mobile_core.MobileThreadActions
import uniffi.mousse_mobile_core.MobileThreadMedia
import uniffi.mousse_mobile_core.fileRefusal
import uniffi.mousse_mobile_core.plainBotTags
import uniffi.mousse_mobile_core.quotedReply
import uniffi.mousse_mobile_core.sentQuotes
import uniffi.mousse_mobile_core.setSendTracing
import uniffi.mousse_mobile_core.slashQuery
import uniffi.mousse_mobile_core.visibleOutgoing

private const val remoteFilesRefusal = "That isn’t a picture. Attach it with Files."

/** A file other than a picture waiting to go with a message: its copy on this phone and its size. */
internal class PickedFile(val file: MobileFile, val size: Long)

/**
 * Desktop's composer on a phone, laid out as WhatsApp's (MessageComposer): one line, the emoji button at its start,
 * the paperclip and the microphone at its end, and the round send button beside it, turning into Stop while a turn
 * runs and into Done while dictating. It sits directly on the keyboard. Once the keyboard is up and the first letter is
 * typed, emoji and the microphone step aside for the text; they come back when the field is emptied. The paperclip opens
 * Photos, Camera and Files. `/` at the start of a message lists the computer's commands and skills, `/` after a space
 * or a line break its skills, and `@` its skills and files; in a bot chat `@` lists the other bots to tag
 * ([mentionBots]). The thread's model, effort and access live in its title bar's controls.
 */
@Composable
internal fun ThreadComposer(
    composer: MobileComposer,
    working: Boolean,
    controls: MobileThreadActions? = null,
    runId: String? = null,
    enabled: Boolean = true,
    photoLimit: Int = 16,
    computer: String = "",
    newThread: (() -> Unit)? = null,
    placeholder: String = "Message",
    /** A model or access change is on its way: sends wait for it. */
    settingsSaving: Boolean = false,
    /** A bot chat's other bots, for `@`. */
    mentionBots: BotMentionFeed? = null,
    /** Gets the draft's length as it changes (an empty thread's mark fills with it). */
    draft: MutableIntState? = null,
    reply: ReplyDraft? = null,
    onReplyDone: () -> Unit = {},
) {
    val c = Mousse.colors
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var field by remember(composer) { mutableStateOf(TextFieldValue("")) }
    val text = field.text
    SideEffect { draft?.intValue = text.length }
    val commands = if (controls != null) rememberComposerCommands(controls, computer, newThread != null) else null
    val bots = if (mentionBots != null) remember(composer) { BotMentions() } else null
    val focus = remember { FocusRequester() }
    var messageFocused by remember { mutableStateOf(false) }
    // Dictation (the phone's own recognizer): what is heard streams into the field where the caret was, the final
    // text replaces it, and Cancel puts the field back as it was.
    var heardInto by remember(composer) { mutableStateOf<TextFieldValue?>(null) }
    val dictation = rememberDictation { heard ->
        heardInto?.let { field = withHeard(it, heard) }
        heardInto = null
    }
    LaunchedEffect(dictation.listening) {
        if (dictation.listening) heardInto = field
        else heardInto?.let { field = it; heardInto = null }
    }
    LaunchedEffect(dictation.partial) {
        val base = heardInto ?: return@LaunchedEffect
        if (dictation.listening) field = withHeard(base, dictation.partial)
    }
    // The emoji panel takes the keyboard's place at the keyboard's height; its search field brings the keyboard back
    // under a short panel. Picks go in at the caret.
    val keyboard = LocalSoftwareKeyboardController.current
    var emojiOpen by rememberSaveable { mutableStateOf(false) }
    var emojiSearching by remember { mutableStateOf(false) }
    var emojiGroups by remember { mutableStateOf<List<EmojiGroup>?>(null) }
    val emojiRecents = remember(context) { EmojiRecents(context) }
    var recentPicks by remember { mutableStateOf(emptyList<String>()) }
    val landscape = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE
    var keyboardPx by remember(landscape) { mutableIntStateOf(0) }
    var keyboardShown by remember { mutableStateOf(false) }
    KeyboardHeight { px ->
        if (px > keyboardPx) keyboardPx = px
        keyboardShown = px > 0
    }
    LaunchedEffect(emojiOpen) {
        if (!emojiOpen) return@LaunchedEffect
        emojiSearching = false
        // Recent is read when the panel opens, so it doesn't move under the finger while picking.
        recentPicks = withContext(Dispatchers.IO) { emojiRecents.load() }
        if (emojiGroups == null) emojiGroups = withContext(Dispatchers.Default) { EmojiCatalog.groups() }
    }
    LaunchedEffect(keyboardShown) {
        // The keyboard came back for the message field (a tap on it): the panel gives way.
        if (keyboardShown && emojiOpen && !emojiSearching) emojiOpen = false
        // The keyboard went some other way than the search's back arrow (the back key): the full panel returns.
        if (!keyboardShown && emojiSearching) emojiSearching = false
    }
    BackHandler(enabled = emojiOpen && !emojiSearching) { emojiOpen = false }
    LaunchedEffect(dictation.listening) { if (dictation.listening) emojiOpen = false }
    var photos by remember(composer) { mutableStateOf(emptyList<MobilePhoto>()) }
    var files by remember(composer) { mutableStateOf(emptyList<PickedFile>()) }
    var attaching by remember(composer) { mutableStateOf(false) }
    var policy by remember(composer) { mutableStateOf<MobileFilePolicy?>(null) }
    var pending by remember(composer) { mutableStateOf(composer.hasPending()) }
    var sending by remember(composer) { mutableStateOf(false) }
    var notice by remember(composer) { mutableStateOf<String?>(null) }
    var discarding by remember(composer) { mutableStateOf(false) }
    // Room for more pictures. A bot's chat counts its files against the same limit.
    fun photosLeft() = photoLimit - photos.size - (if (policy?.pictures == true) files.size else 0)
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.GetMultipleContents()) { items ->
        if (!enabled || photoLimit == 0) return@rememberLauncherForActivityResult
        scope.launch {
            val results = withContext(Dispatchers.IO) {
                items.take(photosLeft().coerceAtLeast(0)).map { copyPhoto(context, it) }
            }
            photos = photos + results.mapNotNull { it.first }
            notice = results.firstNotNullOfOrNull { it.second }
        }
    }
    // The camera writes into a file of ours; its path survives the camera's activity taking over.
    var shot by rememberSaveable { mutableStateOf<String?>(null) }
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { taken ->
        val file = shot?.let(::File) ?: return@rememberLauncherForActivityResult
        shot = null
        if (taken && enabled && photosLeft() > 0 && file.length() > 0) photos = photos + MobilePhoto(file.path, "Photo")
        else file.delete()
    }
    fun openCamera() {
        val folder = File(context.cacheDir, "camera").apply { mkdirs() }
        val file = File.createTempFile("photo-", ".jpg", folder)
        try {
            shot = file.path
            camera.launch(FileProvider.getUriForFile(context, "${context.packageName}.files", file))
        } catch (_: ActivityNotFoundException) {
            shot = null
            file.delete()
            notice = "This phone has no camera app."
        }
    }
    val cameraAllowed = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) openCamera() else notice = "Allow the camera for Mousse in Settings to take a photo here."
    }
    val pickFiles = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { items ->
        val allowed = policy?.takeIf { it.accepted } ?: return@rememberLauncherForActivityResult
        if (!enabled) return@rememberLauncherForActivityResult
        scope.launch {
            var picked = files
            var refusal: String? = null
            val alongside = if (allowed.pictures) photos.size else 0
            for (item in items) {
                val (file, reason) = withContext(Dispatchers.IO) { copyFile(context, item, allowed, picked, alongside) }
                if (file != null) picked = picked + file
                if (refusal == null) refusal = reason
            }
            files = picked
            notice = refusal
        }
    }
    LaunchedEffect(attaching) {
        if (attaching) policy = composer.filePolicy()
    }
    fun dropAttachments() {
        photos.forEach { File(it.path).delete() }
        photos = emptyList()
        files.forEach { File(it.file.path).delete() }
        files = emptyList()
    }
    // Leaving the chat drops what was picked and not sent; a send under way keeps its copies (the sweep at start-up
    // takes them later).
    val leftBehind by rememberUpdatedState(Triple(photos, files, sending))
    DisposableEffect(composer) {
        onDispose {
            val (photosLeftBehind, filesLeftBehind, busy) = leftBehind
            if (!busy) {
                photosLeftBehind.forEach { File(it.path).delete() }
                filesLeftBehind.forEach { File(it.file.path).delete() }
            }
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
                        dropAttachments()
                    }
                    discarding = false
                }) { Text("Discard", style = Mousse.type.subhead, color = c.danger) }
            },
            dismissButton = { TextButton(onClick = { discarding = false }) { Text("Cancel", style = Mousse.type.subhead, color = c.text) } },
        )
    }
    if (attaching) {
        val room = photosLeft()
        val hasCamera = remember { context.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY) }
        val known = policy
        AttachSheet(
            listOf(
                AttachOption(MousseIcons.image, "Photos", if (room > 0) null else "This message has all the photos it can carry.",
                    enabled = room > 0) { pick.launch("image/*") },
                AttachOption(MousseIcons.camera, "Camera", if (hasCamera) null else "This phone has no camera.",
                    enabled = hasCamera && room > 0) {
                    if (ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) openCamera()
                    else cameraAllowed.launch(Manifest.permission.CAMERA)
                },
                AttachOption(MousseIcons.file, "Files", filesDetail(known), enabled = known?.accepted == true) {
                    pickFiles.launch(arrayOf("*/*"))
                },
            ),
            onDismiss = { attaching = false },
        )
    }
    val attached = photos.isNotEmpty() || files.isNotEmpty()
    val locked = !enabled || pending || sending
    val listening = dictation.listening
    val stopping = working && controls != null && runId != null && !pending && text.isBlank() && !attached && !listening
    val canSteer = working && controls != null && runId != null && !pending && !attached && text.isNotBlank() &&
        !listening && commands?.command(text) == null
    // As on desktop, a picked skill needs words to go with it.
    val words = commands?.skillIn(text)?.second ?: text
    val ready = enabled && !settingsSaving && !sending && !listening && (pending || words.isNotBlank() || attached)
    // Typing with the keyboard up: emoji and the microphone step aside so the text has the room (not while the emoji
    // panel is open, where the button is the way back to the keyboard).
    val typing = messageFocused && keyboardShown && text.isNotEmpty() && !emojiOpen && !listening
    // A `/` or `@` list is showing: Back and Escape close it until the next keystroke.
    val listShowing = !locked && (commands?.view(field)?.let { it is CommandView.Slash || it is CommandView.Mention } == true ||
        bots?.query(field) != null)
    fun closeLists() {
        commands?.dismiss()
        bots?.dismiss()
    }
    BackHandler(enabled = listShowing) { closeLists() }
    // Starting a reply puts the caret in the field, as a chat app does.
    LaunchedEffect(reply) {
        if (reply != null && enabled) {
            focus.requestFocus()
            keyboard?.show()
        }
    }

    fun steer(draft: String = text) {
        val run = runId ?: return
        sending = true
        notice = null
        val quoting = reply
        scope.launch {
            try {
                val failure = controls?.steer(run, quoting?.quote?.let { quotedReply(it, draft) } ?: draft)
                notice = failure?.reason
                if (failure == null) {
                    field = TextFieldValue("")
                    if (quoting != null) onReplyDone()
                }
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
        val typed = if (pending || attached) text else runCommand(text) ?: return
        // A bot picked from the `@` list goes as desktop's tag.
        val message = bots?.expand(typed) ?: typed
        // A picked skill is written `@name`; it goes with the message as its skill, as on desktop.
        val skill = if (pending) null else commands?.skillIn(message)
        sending = true
        notice = null
        setSendTracing(android.util.Log.isLoggable("MousseSend", android.util.Log.DEBUG))
        sendTrace("tap")
        // A reply goes as desktop sends it: a quote in the text, and in a bot chat the answered message's id.
        val quoting = if (pending) null else reply
        scope.launch {
            try {
                val words = skill?.second ?: message
                val result = if (pending) composer.retry() else composer.sendMessage(
                    quoting?.quote?.let { quotedReply(it, words) } ?: words, photos, files.map { it.file }, skill?.first,
                    quoting?.messageId,
                )
                pending = composer.hasPending()
                sendTrace("finished")
                val failure = result.failure
                notice = result.reason ?: failure?.label
                // A message the computer may still take keeps its reply in the pending copy; the bar goes either way.
                if (quoting != null && (failure == null || pending)) onReplyDone()
                if (failure == null) {
                    field = TextFieldValue("")
                    bots?.sent()
                    dropAttachments()
                }
            } finally {
                sending = false
            }
        }
    }

    // With the full emoji panel open the keyboard is down, and the panel reaches the screen's edge as the keyboard did.
    val emojiFull = emojiOpen && !emojiSearching
    Column(
        Modifier.fillMaxWidth().windowInsetsPadding(
            if (emojiFull) WindowInsets(0, 0, 0, 0)
            else WindowInsets.ime.union(WindowInsets.navigationBars).only(WindowInsetsSides.Bottom),
        ),
    ) {
    Column(
        Modifier.fillMaxWidth()
            .padding(start = MousseTokens.space2, end = MousseTokens.space2, top = 6.dp, bottom = MousseTokens.space2),
    ) {
        notice?.let {
            Text(it, style = Mousse.type.footnote, color = c.danger, modifier = Modifier.padding(start = 10.dp, bottom = 6.dp))
        }
        dictation.message?.let { DictationNote(it, dictation.settingsNeeded, dictation::openSettings, dictation::dismissMessage) }
        if (enabled && pending && !sending) {
            Row(Modifier.fillMaxWidth().padding(start = 4.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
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
        if (bots != null && mentionBots != null && enabled && !pending) {
            BotMentionList(bots, field, mentionBots) { edited ->
                field = edited
                focus.requestFocus()
            }
        }
        MessageComposer(
            // Focus coming to the message field from elsewhere (such as the emoji search) closes the panel; the
            // keyboard stays up then, so the keyboard rule below doesn't see it.
            modifier = Modifier.onFocusChanged {
                messageFocused = it.hasFocus
                if (it.hasFocus) emojiOpen = false
            },
            value = field,
            onValueChange = {
                if (it.text != field.text) {
                    commands?.typed()
                    bots?.typed()
                }
                field = it
            },
            // The field waits while dictation writes into it.
            enabled = !locked && !listening,
            placeholder = placeholder,
            focusRequester = focus,
            // Escape on a hardware keyboard closes a `/` or `@` list, as on desktop.
            textModifier = Modifier.onPreviewKeyEvent { event ->
                if (listShowing && event.key == Key.Escape && event.type == KeyEventType.KeyDown) {
                    closeLists()
                    true
                } else false
            },
            top = if (!attached && reply == null) null else {
                {
                    reply?.let { ReplyPreviewBar(it.title, it.snippet, onReplyDone) }
                    if (attached) AttachmentRow {
                        for (photo in photos) PhotoAttachment(photo, removable = !locked) {
                            File(photo.path).delete()
                            photos = photos.filterNot { it.path == photo.path }
                        }
                        for (picked in files) AttachmentChip(picked.file.name, removable = !locked, file = true,
                            detail = fileSize(picked.size), onRemove = {
                                File(picked.file.path).delete()
                                files = files.filterNot { it.file.path == picked.file.path }
                            })
                    }
                }
            },
            leading = {
                // Emoji at the start, as WhatsApp's; folded away it leaves the text its usual margin.
                Tucked(typing || listening, slide = 12.dp, rest = MousseTokens.space4) {
                    IconButton(
                        if (emojiOpen) MousseIcons.keyboard else MousseIcons.smile,
                        if (emojiOpen) "Keyboard" else "Emoji",
                        {
                            if (emojiOpen) {
                                emojiOpen = false
                                focus.requestFocus()
                                keyboard?.show()
                            } else {
                                keyboard?.hide()
                                emojiOpen = true
                            }
                        },
                        enabled = !locked && !typing && !listening,
                    )
                }
            },
            trailing = {
                if (canSteer) {
                    Box(Modifier.heightIn(min = MousseTokens.touch).padding(end = 2.dp), contentAlignment = Alignment.Center) {
                        Text(
                            "Steer",
                            style = Mousse.type.subhead,
                            color = if (settingsSaving || sending) c.textMuted else c.accentText,
                            modifier = Modifier.clip(MousseShapes.pill).background(c.accentTint)
                                .clickable(enabled = !settingsSaving && !sending, role = Role.Button) { steer() }
                                .padding(horizontal = 12.dp, vertical = 7.dp),
                        )
                    }
                }
                if (photoLimit > 0 && !listening) {
                    IconButton(MousseIcons.paperclip, "Attach", { attaching = true }, enabled = !locked)
                }
                if (!listening) {
                    Tucked(typing) { MicButton(listening = false, onClick = dictation::start, enabled = !locked && !typing) }
                }
            },
            action = {
                SendButton(
                    kind = when {
                        listening -> SendButtonKind.Done
                        pending -> SendButtonKind.Retry
                        stopping -> SendButtonKind.Stop
                        working -> SendButtonKind.Queue
                        else -> SendButtonKind.Send
                    },
                    ready = when {
                        listening -> true
                        stopping -> !sending
                        else -> ready
                    },
                    busy = if (listening) dictation.finishing else sending,
                    onClick = {
                        when {
                            listening -> dictation.finish()
                            stopping -> stop()
                            else -> send()
                        }
                    },
                )
            },
            // While dictating, desktop's recorder fills the field's line: the time, the wave and Cancel; Done is the
            // round button.
            bottom = if (listening) {
                { DictationListeningBar(dictation, Modifier.padding(end = 2.dp)) }
            } else null,
        )
    }
        if (emojiOpen) {
            val screen = LocalConfiguration.current.screenHeightDp.dp
            val density = LocalDensity.current
            val known = with(density) { keyboardPx.toDp() }
            val full = min(if (keyboardPx > 0) known else if (landscape) 180.dp else 280.dp, screen * 0.5f)
            val groups = emojiGroups
            Box(Modifier.fillMaxWidth().background(c.chrome).then(if (emojiFull) Modifier.navigationBarsPadding() else Modifier)) {
                if (groups == null) {
                    Box(Modifier.fillMaxWidth().height(full), contentAlignment = Alignment.Center) { Spinner() }
                } else {
                    EmojiPicker(
                        groups = listOfNotNull(EmojiCatalog.recent(recentPicks)) + groups,
                        searching = emojiSearching,
                        height = if (emojiSearching) EmojiPickerDefaults.SearchingHeight else full,
                        onPick = { item ->
                            if (!locked && !listening) {
                                field = withTyped(field, item.emoji)
                                emojiRecents.add(item.emoji)
                            }
                        },
                        onBackspace = { if (!locked && !listening) field = withBackspace(field) },
                        onSearchFocus = { emojiSearching = it },
                        search = { EmojiCatalog.search(it) },
                    )
                }
            }
        }
    }
}

/** Reports the keyboard's height in px above the navigation bar (0 when it is down), without recomposing its caller on
 * every frame the keyboard moves. */
@Composable
private fun KeyboardHeight(onChange: (Int) -> Unit) {
    val ime = WindowInsets.ime
    val bars = WindowInsets.navigationBars
    val density = LocalDensity.current
    val report by rememberUpdatedState(onChange)
    LaunchedEffect(ime, bars, density) {
        snapshotFlow { (ime.getBottom(density) - bars.getBottom(density)).coerceAtLeast(0) }.collect { report(it) }
    }
}

/** [base] with [typed] in place of its selection, or at its caret, and the caret after it. */
internal fun withTyped(base: TextFieldValue, typed: String): TextFieldValue {
    val text = base.text
    val start = base.selection.min.coerceIn(0, text.length)
    val end = base.selection.max.coerceIn(start, text.length)
    return TextFieldValue(text.substring(0, start) + typed + text.substring(end), TextRange(start + typed.length))
}

/** [base] without its selection, or without the one character (a whole emoji, flag or family) before its caret. */
internal fun withBackspace(base: TextFieldValue): TextFieldValue {
    val text = base.text
    val start = base.selection.min.coerceIn(0, text.length)
    val end = base.selection.max.coerceIn(start, text.length)
    if (start != end) return TextFieldValue(text.removeRange(start, end), TextRange(start))
    if (start == 0) return base
    val before = characterStart(text, start)
    return TextFieldValue(text.removeRange(before, start), TextRange(before))
}

/**
 * Where the character that ends at [end] starts, keeping a whole emoji together: its joined parts, skin tone, variation
 * selector, keycap or tags, a flag's pair of letters, and a letter's accents. The platform's character breaks depend
 * on its Unicode version (older phones split joined emoji), so the rule is here.
 */
internal fun characterStart(text: String, end: Int): Int {
    if (end <= 0) return 0
    var start = text.offsetByCodePoints(end, -1)
    var point = text.codePointAt(start)
    if (point in REGIONAL_INDICATORS) {
        // Flags are pairs: an odd run of letters before this one means it closes a pair.
        var run = 0
        var at = start
        while (at > 0) {
            val previous = text.offsetByCodePoints(at, -1)
            if (text.codePointAt(previous) !in REGIONAL_INDICATORS) break
            run++
            at = previous
        }
        return if (run % 2 == 1) text.offsetByCodePoints(start, -1) else start
    }
    while (start > 0) {
        val previous = text.offsetByCodePoints(start, -1)
        val before = text.codePointAt(previous)
        when {
            // A mark belongs to what comes before it.
            attaches(point) -> {
                start = previous
                point = before
            }
            // A joiner ties this to the emoji before it.
            before == ZERO_WIDTH_JOINER && previous > 0 -> {
                start = text.offsetByCodePoints(previous, -1)
                point = text.codePointAt(start)
            }
            else -> break
        }
    }
    return start
}

private const val ZERO_WIDTH_JOINER = 0x200D
private val REGIONAL_INDICATORS = 0x1F1E6..0x1F1FF

private fun attaches(point: Int): Boolean = point == 0xFE0F || point == 0xFE0E || point == 0x20E3 ||
    point in 0x1F3FB..0x1F3FF || point in 0xE0020..0xE007F ||
    Character.getType(point).let {
        it == Character.NON_SPACING_MARK.toInt() || it == Character.ENCLOSING_MARK.toInt() ||
            it == Character.COMBINING_SPACING_MARK.toInt()
    }

/**
 * [base] with [heard] put in where its caret or selection was, a space either side where words would otherwise touch,
 * and the caret after it.
 */
internal fun withHeard(base: TextFieldValue, heard: String): TextFieldValue {
    if (heard.isEmpty()) return base
    val text = base.text
    val start = base.selection.min.coerceIn(0, text.length)
    val end = base.selection.max.coerceIn(start, text.length)
    val before = text.substring(0, start)
    val after = text.substring(end)
    val lead = if (before.isNotEmpty() && !before.last().isWhitespace()) " " else ""
    val trail = if (after.isNotEmpty() && !after.first().isWhitespace()) " " else ""
    val inserted = before + lead + heard
    return TextFieldValue(inserted + trail + after, TextRange(inserted.length))
}

/** Why dictation couldn't listen, with the way to Settings when a permission is off for good. */
@Composable
private fun DictationNote(message: String, settings: Boolean, openSettings: () -> Unit, dismiss: () -> Unit) {
    val c = Mousse.colors
    Row(Modifier.fillMaxWidth().padding(bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(message, style = Mousse.type.footnote, color = c.textSecondary, modifier = Modifier.weight(1f).padding(start = 6.dp))
        if (settings) TextButton(onClick = openSettings) { Text("Settings", style = Mousse.type.footnote, color = c.accentText) }
        IconButton(MousseIcons.close, "Dismiss", dismiss, iconSize = 16.dp)
    }
}

/** What the Files row says: what this chat takes, or why it takes nothing. */
private fun filesDetail(policy: MobileFilePolicy?): String? = when {
    policy == null -> "Checking what this computer takes…"
    !policy.accepted -> policy.note
    policy.extensions.isEmpty() -> "Any file, up to ${fileSize(policy.maxBytes.toLong())} together"
    else -> "Documents, text, code and archives, up to ${fileSize(policy.maxBytes.toLong())} together"
}

internal fun fileSize(bytes: Long): String = when {
    bytes >= 1024 * 1024 -> "%.1f MB".format(bytes / (1024.0 * 1024.0)).replace(".0 ", " ")
    bytes >= 1024 -> "${bytes / 1024} KB"
    else -> "$bytes bytes"
}

@Composable
private fun PhotoAttachment(photo: MobilePhoto, removable: Boolean, remove: () -> Unit) {
    var preview by remember(photo.path) { mutableStateOf<Bitmap?>(null) }
    LaunchedEffect(photo.path) {
        preview = withContext(Dispatchers.IO) { decodeSampled(photo.path, 192) }
    }
    AttachmentChip(photo.name, removable, remove, picture = preview?.asImageBitmap())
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

/**
 * A message on its way: your bubble at once, with its pictures from this phone's copies, and Sending…, Sent or Failed
 * to send under it.
 */
@Composable
internal fun OutgoingMessage(row: MobileOutgoing, ownerTint: Boolean = false) {
    LaunchedEffect(row.id) { sendTrace("outbox row composed") }
    val c = Mousse.colors
    val shown = row.pictures.size.toUInt()
    val photosLeft = if (row.photos > shown) row.photos - shown else 0u
    Column(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4, vertical = 6.dp), horizontalAlignment = Alignment.End) {
        if (row.text.isNotEmpty() || photosLeft > 0u || row.files > 0u) Column(
            Modifier.widthIn(max = 520.dp).fillMaxWidth(0.86f).wrapEnd()
                .clip(if (ownerTint) OwnerBubbleShape else MousseShapes.bubble)
                .background(if (ownerTint) c.ownerBubble else c.bubble)
                .padding(horizontal = 14.dp, vertical = 10.dp),
        ) {
            if (row.text.isNotEmpty()) {
                val parts = remember(row.text) { sentQuotes(row.text) }
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    for (part in parts) {
                        if (part.quote) ReplyQuote(null, part.text) else Text(plainBotTags(part.text), style = Mousse.type.body, color = c.text)
                    }
                }
            }
            if (photosLeft > 0u) Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = if (row.text.isNotEmpty()) 6.dp else 0.dp)) {
                Icon(MousseIcons.image, c.textSecondary, size = 16.dp)
                Spacer(Modifier.width(6.dp))
                Text(if (photosLeft == 1u) "Photo" else "$photosLeft photos", style = Mousse.type.footnote, color = c.textSecondary)
            }
            if (row.files > 0u) Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = if (row.text.isNotEmpty() || photosLeft > 0u) 6.dp else 0.dp)) {
                Icon(MousseIcons.paperclip, c.textSecondary, size = 16.dp)
                Spacer(Modifier.width(6.dp))
                Text(if (row.files == 1u) "File" else "${row.files} files", style = Mousse.type.footnote, color = c.textSecondary)
            }
        }
        if (row.pictures.isNotEmpty()) {
            val items = remember(row.pictures) { row.pictures.map(::localPicture) }
            MessageMedia(items, localMediaReader, row.id,
                Modifier.padding(top = if (row.text.isNotEmpty() || photosLeft > 0u || row.files > 0u) 6.dp else 0.dp))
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

/** The room above a message: small within a run of messages from one side, more where the side changes. */
internal fun messageGap(grouped: Boolean) = if (grouped) 3.dp else 14.dp

internal val OwnerBubbleShape = androidx.compose.foundation.shape.RoundedCornerShape(18.dp, 18.dp, 5.dp, 18.dp)

/**
 * Copies a picked file into the app's cache for the message, refusing it first by what this chat takes (count, type,
 * size), and again by its real size while copying when the picker didn't say.
 */
private fun copyFile(
    context: Context,
    uri: Uri,
    policy: MobileFilePolicy,
    picked: List<PickedFile>,
    alongside: Int,
): Pair<PickedFile?, String?> {
    val resolver = context.contentResolver
    var name = "File"
    var size = -1L
    try {
        resolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME, android.provider.OpenableColumns.SIZE), null, null, null)
            ?.use { cursor ->
                if (cursor.moveToFirst()) {
                    cursor.getString(0)?.let { name = it }
                    if (!cursor.isNull(1)) size = cursor.getLong(1)
                }
            }
    } catch (_: RuntimeException) {
        return null to "That file couldn’t be opened."
    }
    val count = (picked.size + alongside).toUInt()
    val bytes = picked.sumOf { it.size }
    // A size the picker doesn't know is checked after the copy instead.
    if (size > 0) fileRefusal(policy, name, size.toULong(), count, bytes.toULong())?.let { return null to it }
    val room = policy.maxBytes.toLong() - bytes
    val folder = File(context.cacheDir, "picked-files").apply { mkdirs() }
    val file = File.createTempFile("picked-file-", ".bin", folder)
    return try {
        var copied = 0L
        requireNotNull(resolver.openInputStream(uri)).use { input ->
            file.outputStream().use { output ->
                val buffer = ByteArray(64 * 1024)
                while (true) {
                    val read = input.read(buffer)
                    if (read < 0) break
                    copied += read
                    // One byte past the room is enough to name the refusal.
                    if (copied > room) break
                    output.write(buffer, 0, read)
                }
            }
        }
        val refusal = fileRefusal(policy, name, copied.toULong(), count, bytes.toULong())
        if (refusal != null) {
            file.delete()
            null to refusal
        } else {
            PickedFile(MobileFile(file.path, name), copied) to null
        }
    } catch (_: Exception) {
        file.delete()
        null to "That file couldn’t be opened."
    }
}

/**
 * Deletes picked photos and files a run of the app left behind (a send that never finished, an app closed mid-pick)
 * once they are a day old.
 */
internal fun sweepPickedFiles(cache: File, now: Long = System.currentTimeMillis()) {
    val dayAgo = now - 24 * 60 * 60 * 1000L
    val left = listOf("picked-files", "camera").flatMap { File(cache, it).listFiles()?.toList().orEmpty() } +
        cache.listFiles { file -> file.name.startsWith("picked-photo-") }.orEmpty()
    left.filter { it.isFile && it.lastModified() < dayAgo }.forEach { it.delete() }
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
