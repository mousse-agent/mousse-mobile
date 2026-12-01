package work.mousse.mobile

import android.icu.text.BreakIterator
import androidx.compose.runtime.LaunchedEffect
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.mousse_mobile_core.emojiRecentAfter
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.platform.LocalContext
import android.graphics.BitmapFactory
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberTopAppBarState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.unit.dp
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.sin
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone

/** The gallery's sections in order: `components/<id>` shows one of them; `components/sheet` also opens the sheet. */
private val gallerySections = listOf(
    "buttons" to "Buttons", "icons" to "Icon buttons and icons", "fields" to "Text and search fields",
    "status" to "Status chips and marks", "links" to "Link chips", "lists" to "Lists", "states" to "States and loading",
    "progress" to "Progress", "surfaces" to "Lit surfaces", "composer" to "Composer", "suggestions" to "Composer suggestions",
    "emoji" to "Emoji picker", "dictation" to "Dictation", "sheet" to "Sheet", "panel" to "Detail panel",
    "faces" to "Bot faces", "type" to "Type",
    "home" to "Home", "messages" to "Message actions",
)

private val faceStates = listOf("idle", "working", "needs_you", "stuck", "paused", "happy")

/**
 * Debug-only: every component of the UI library (android/ui) in its states, grouped by section, on demo route
 * `components` (docs/agent-ui-loop.md). Nothing here talks to a computer; the emoji section reads the core's built-in
 * emoji list.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ComponentGallery(section: String?) {
    var sheetOpen by remember { mutableStateOf(section == "sheet") }
    val shown = gallerySections.filter { section == null || it.first == section }.ifEmpty { gallerySections }
    val scroll = TopAppBarDefaults.exitUntilCollapsedScrollBehavior(rememberTopAppBarState())
    Screen(Modifier.nestedScroll(scroll.nestedScrollConnection)) {
        LargeTitleBar("Components", scroll)
        LazyColumn(Modifier.fillMaxSize(), contentPadding = listPadding()) {
            for ((id, title) in shown) {
                item(key = "label-$id") { SectionLabel(title) }
                when (id) {
                    "buttons" -> item(key = id) { Buttons() }
                    "icons" -> item(key = id) { IconButtons() }
                    "fields" -> item(key = id) { Fields() }
                    "status" -> item(key = id) { Statuses() }
                    "links" -> item(key = id) { LinkChips() }
                    "lists" -> lists()
                    "states" -> item(key = id) { States() }
                    "progress" -> item(key = id) { Progress() }
                    "surfaces" -> item(key = id) { Surfaces() }
                    "composer" -> item(key = id) { Composers() }
                    "suggestions" -> item(key = id) { Suggestions() }
                    "emoji" -> item(key = id) { EmojiPickers() }
                    "dictation" -> item(key = id) { Dictation() }
                    "sheet" -> item(key = id) {
                        Padded { MousseButton("Show sheet", { sheetOpen = true }, icon = MousseIcons.more) }
                    }
                    "panel" -> item(key = id) { DetailPanels() }
                    "faces" -> item(key = id) { Faces() }
                    "type" -> item(key = id) { TypeScale() }
                    "home" -> item(key = id) { Home() }
                    "messages" -> item(key = id) { MessageActionParts() }
                }
            }
        }
    }
    if (sheetOpen) GallerySheet { sheetOpen = false }
}

@Composable
private fun Padded(content: @Composable () -> Unit) {
    Column(
        Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4),
        verticalArrangement = Arrangement.spacedBy(MousseTokens.space2),
    ) { content() }
}

@Composable
private fun Caption(text: String, modifier: Modifier = Modifier) {
    Text(text, style = Mousse.type.caption, color = Mousse.colors.textMuted, modifier = modifier)
}

@Composable
private fun Composers() = Padded {
    var draft by remember { mutableStateOf(TextFieldValue("")) }
    val emoji: @Composable RowScope.() -> Unit = { IconButton(MousseIcons.smile, "Emoji", {}) }
    val tools: @Composable RowScope.() -> Unit = {
        IconButton(MousseIcons.paperclip, "Attach", {})
        MicButton(listening = false, onClick = {})
    }
    Caption("Empty: emoji, the field, the paperclip and the mic, and the quiet send circle beside it")
    MessageComposer(draft, { draft = it }, leading = emoji, trailing = tools, action = { SendButton(SendButtonKind.Send, false, false, {}) })
    Caption("Typing: emoji and the mic have stepped aside")
    MessageComposer(
        TextFieldValue("Summarise the release notes"), {},
        leading = { Tucked(true, slide = 12.dp, rest = MousseTokens.space4) { IconButton(MousseIcons.smile, "Emoji", {}) } },
        trailing = {
            IconButton(MousseIcons.paperclip, "Attach", {})
            Tucked(true) { MicButton(listening = false, onClick = {}) }
        },
        action = { SendButton(SendButtonKind.Send, true, false, {}) },
    )
    Caption("A picture and a file waiting, with words")
    MessageComposer(
        TextFieldValue("Summarise the release notes"), {},
        top = {
            AttachmentRow {
                AttachmentChip("Photo", removable = true, onRemove = {})
                AttachmentChip("release-notes.pdf", removable = true, onRemove = {}, file = true, detail = "214 KB")
            }
        },
        leading = emoji, trailing = tools,
        action = { SendButton(SendButtonKind.Send, true, false, {}) },
    )
    Caption("Stop while a turn runs, Queue, Retry, sending, and Done while dictating")
    Row(horizontalArrangement = Arrangement.spacedBy(MousseTokens.space2)) {
        SendButton(SendButtonKind.Stop, true, false, {})
        SendButton(SendButtonKind.Queue, true, false, {})
        SendButton(SendButtonKind.Retry, true, false, {})
        SendButton(SendButtonKind.Send, true, true, {})
        SendButton(SendButtonKind.Done, true, false, {})
    }
    Caption("The paperclip's sheet, on a computer that doesn't take files yet")
    AttachOptions(
        listOf(
            AttachOption(MousseIcons.image, "Photos", onPick = {}),
            AttachOption(MousseIcons.camera, "Camera", onPick = {}),
            AttachOption(MousseIcons.file, "Files", "Your computer doesn’t accept files from phones yet.", enabled = false, onPick = {}),
        ),
    ) {}
    Caption("An empty thread's mark: drawn in, swaying, and filling as the draft grows")
    Row(horizontalArrangement = Arrangement.spacedBy(MousseTokens.space4)) {
        AnimatedMousseMark({ 0f })
        AnimatedMousseMark({ 0.45f })
        AnimatedMousseMark({ 1f })
    }
}

@Composable
private fun Suggestions() = Padded {
    val steer = Suggestion("steer", "/steer", "Inject guidance mid-turn", MousseIcons.steer, hint = "<prompt>")
    ComposerSuggestions(
        listOf(
            SuggestionSection("Recent", listOf(steer)),
            SuggestionSection("Commands", listOf(Suggestion("stop", "/stop", "Stop the running turn", MousseIcons.stop))),
            SuggestionSection("Skills", listOf(
                Suggestion("review", "review", "Review a pull request in one pass", MousseIcons.skill, badge = "Project"),
            )),
            SuggestionSection("Files", listOf(
                Suggestion("file", "docs/release.md", icon = MousseIcons.file, tint = Mousse.colors.textSecondary),
            )),
        ),
        {},
    )
    Caption("Loading, empty and failed")
    ComposerSuggestions(emptyList(), {}, loading = true)
    ComposerSuggestions(emptyList(), {}, note = "Nothing matches. Send it as a message.")
    ComposerSuggestions(emptyList(), {}, note = "Couldn’t load commands. The computer is offline.", noteTone = Tone.Danger)
    Caption("Hint after picking a command")
    ComposerHint(steer, {})
}

/** The emoji picker on the real list (what this phone draws), with a recent row to start from. */
@Composable
private fun EmojiPickers() = Padded {
    val c = Mousse.colors
    var all by remember { mutableStateOf<List<EmojiGroup>?>(null) }
    LaunchedEffect(Unit) { all = withContext(Dispatchers.Default) { EmojiCatalog.groups() } }
    val groups = all ?: return@Padded Spinner()
    // An in-memory recent row, kept by the core's rule, so the gallery looks the same on every run.
    var recent by remember { mutableStateOf(listOf("😂", "👍", "❤️", "🔥", "🎉", "🙏", "😅", "✅")) }
    val shown = listOfNotNull(EmojiCatalog.recent(recent)) + groups
    var draft by remember { mutableStateOf("") }
    var searching by remember { mutableStateOf(false) }
    Caption("Full: ${groups.sumOf { it.items.size }} emoji this phone draws. Tap one, hold backspace, tap a tab or search")
    Text(
        draft.ifEmpty { "Picks show here" }, style = Mousse.type.body, color = if (draft.isEmpty()) c.placeholder else c.text,
        maxLines = 1, modifier = Modifier.fillMaxWidth().clip(MousseShapes.control).background(c.raised).padding(12.dp),
    )
    EmojiPicker(
        shown, searching, if (searching) EmojiPickerDefaults.SearchingHeight else 320.dp,
        onPick = { draft += it.emoji; recent = emojiRecentAfter(recent, it.emoji) },
        onBackspace = { draft = draft.withoutLastCharacter() },
        onSearchFocus = { searching = it },
        search = { EmojiCatalog.search(it) },
        modifier = Modifier.clip(MousseShapes.control),
    )
    Caption("Searching, with a query and no keyboard")
    EmojiPicker(
        shown, true, EmojiPickerDefaults.SearchingHeight, {}, {}, {}, { EmojiCatalog.search(it) },
        Modifier.clip(MousseShapes.control), initialQuery = "heart",
    )
    EmojiPicker(
        shown, true, EmojiPickerDefaults.SearchingHeight, {}, {}, {}, { EmojiCatalog.search(it) },
        Modifier.clip(MousseShapes.control), initialQuery = "zzz qq",
    )
}

/** The text without its last user-perceived character, so a family or a flag goes in one press. */
private fun String.withoutLastCharacter(): String {
    if (isEmpty()) return this
    val breaks = BreakIterator.getCharacterInstance().also { it.setText(this) }
    return substring(0, breaks.preceding(length).coerceAtLeast(0))
}

/** Recent loudness for the still pictures: quiet, then a voice. */
private val sampleLevels = LevelMeter.preview(List(WAVE_BARS) { i -> if (i < 5) 0.03f * i else 0.2f + 0.7f * abs(sin(i * 0.7f) * cos(i * 0.23f)) })

@Composable
private fun Dictation() = Padded {
    val c = Mousse.colors
    // Live first, so the UI walk's tap on "Dictate" finds it.
    var typed by remember { mutableStateOf("") }
    val dictation = rememberDictation { text -> typed = listOf(typed.trim(), text).filter { it.isNotEmpty() }.joinToString(" ") }
    Caption("Live: tap the mic, then Done or Cancel")
    Column(Modifier.fillMaxWidth().lit(MousseShapes.composer, c.raised, LitKind.Composer).clip(MousseShapes.composer)) {
        Box(Modifier.fillMaxWidth().heightIn(min = MousseTokens.touch).padding(horizontal = 14.dp, vertical = 12.dp)) {
            if (dictation.listening) {
                Text(
                    buildAnnotatedString {
                        append(typed)
                        if (typed.isNotBlank() && dictation.partial.isNotEmpty()) append(" ")
                        withStyle(SpanStyle(color = c.textSecondary)) { append(dictation.partial) }
                    },
                    style = Mousse.type.body, color = c.text,
                )
            } else {
                BasicTextField(
                    typed, { typed = it }, textStyle = Mousse.type.body.copy(color = c.text), cursorBrush = SolidColor(c.accent),
                    modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Message" },
                )
                if (typed.isEmpty()) Text("Message", style = Mousse.type.body, color = c.placeholder)
            }
        }
        if (dictation.listening) {
            DictationListeningBar(dictation, Modifier.padding(4.dp), withDone = true)
        } else {
            Row(Modifier.fillMaxWidth().padding(4.dp), horizontalArrangement = Arrangement.End) {
                MicButton(listening = false, onClick = dictation::start)
            }
        }
    }
    dictation.message?.let { Text(it, style = Mousse.type.footnote, color = c.danger) }
    Caption("MicButton: idle, listening and disabled")
    Row(verticalAlignment = Alignment.CenterVertically) {
        MicButton(listening = false, onClick = {})
        MicButton(listening = true, onClick = {})
        MicButton(listening = false, onClick = {}, enabled = false)
    }
    Caption("ListeningBar, then finishing after Done")
    for (finishing in listOf(false, true)) {
        Box(Modifier.fillMaxWidth().lit(MousseShapes.composer, c.raised, LitKind.Composer).padding(4.dp)) {
            ListeningBar(if (finishing) 83 else 7, sampleLevels, {}, onDone = {}, finishing = finishing)
        }
    }
    Caption("Messages")
    for ((error, settings) in listOf(
        DictationError.PermissionDenied to true, DictationError.Unavailable to false, DictationError.NoSpeech to false,
    )) Text(dictationMessage(error, settings), style = Mousse.type.footnote, color = c.textSecondary)
}

@Composable
private fun Buttons() = Padded {
    for ((kind, name) in listOf(
        ButtonKind.Primary to "Primary", ButtonKind.Neutral to "Neutral",
        ButtonKind.Quiet to "Quiet", ButtonKind.Danger to "Danger",
    )) {
        Row(horizontalArrangement = Arrangement.spacedBy(MousseTokens.space2)) {
            MousseButton(name, {}, Modifier.weight(1f), kind = kind)
            MousseButton("$name, disabled", {}, Modifier.weight(1f), kind = kind, enabled = false)
        }
    }
    MousseButton("With an icon", {}, Modifier.fillMaxWidth(), icon = MousseIcons.plus)
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun IconButtons() = Padded {
    val c = Mousse.colors
    Row(verticalAlignment = Alignment.CenterVertically) {
        IconButton(MousseIcons.plus, "Add", {}, tint = c.accentText)
        IconButton(MousseIcons.back, "Back", {}, tint = c.text)
        IconButton(MousseIcons.search, "Search", {})
        IconButton(MousseIcons.more, "More", {})
        IconButton(MousseIcons.close, "Close, disabled", {}, enabled = false)
        CopyButton("Copy") { "Copied from the component gallery" }
    }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(MousseTokens.space2), verticalArrangement = Arrangement.spacedBy(MousseTokens.space2)) {
        for (icon in MousseIcons.all) {
            Column(Modifier.width(76.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                IconTile(icon, c.textSecondary)
                Caption(icon.name, Modifier.padding(top = 2.dp))
            }
        }
    }
}

@Composable
private fun Fields() = Padded {
    var empty by remember { mutableStateOf("") }
    var filled by remember { mutableStateOf("Studio Mac") }
    var search by remember { mutableStateOf("") }
    var searching by remember { mutableStateOf("bots") }
    MousseTextField(empty, { empty = it }, "Empty", placeholder = "A placeholder")
    MousseTextField(filled, { filled = it }, "Filled")
    MousseTextField("Can’t change this", {}, "Disabled", enabled = false)
    SearchField(search, { search = it }, "Search threads")
    SearchField(searching, { searching = it }, "Search threads")
}

/** Links in text as chips (LinkChip): a thread with its state, one the phone can't open, a bot, a computer-only link. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun LinkChips() = Padded {
    var actions by remember { mutableStateOf<LinkChipLook?>(null) }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(MousseTokens.space2), verticalArrangement = Arrangement.spacedBy(MousseTokens.space2)) {
        for (look in listOf(
            LinkChipLook(MousseIcons.chat, "Fix flaky pairing test", "Working", Tone.Running),
            LinkChipLook(MousseIcons.chat, "Pick a chart library", "Needs you", Tone.NeedsYou),
            LinkChipLook(MousseIcons.chat, "Upgrade Gradle to 9", "Failed", Tone.Danger),
            LinkChipLook(MousseIcons.chat, "A thread"),
            LinkChipLook(MousseIcons.chat, "A very long thread title that keeps going past the chip's width", "Done", Tone.Success),
            LinkChipLook(MousseIcons.lock, "Plusie’s run", "Can’t open here", quiet = true),
            LinkChipLook(MousseIcons.offline, "Nightly build", "Offline", quiet = true),
            LinkChipLook(MousseIcons.bot, "Plusie"),
            LinkChipLook(MousseIcons.computer, "Mousse Plus sign-up", "On computer", quiet = true),
        )) LinkChip(look, onClick = {}, onLongClick = { actions = look }, modifier = Modifier.height(28.dp))
    }
    actions?.let { look -> LinkActionsSheet(look.label, "mousse://thread/t-running", onDismiss = { actions = null }, onOpen = {}) }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Statuses() = Padded {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(MousseTokens.space2), verticalArrangement = Arrangement.spacedBy(MousseTokens.space2)) {
        for ((tone, name) in listOf(
            Tone.Neutral to "Neutral", Tone.Running to "Running", Tone.Success to "Success", Tone.Warning to "Warning",
            Tone.Danger to "Danger", Tone.NeedsYou to "Needs you", Tone.Accent to "Accent",
        )) StatusChip(name, tone)
    }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(MousseTokens.space3), verticalArrangement = Arrangement.spacedBy(MousseTokens.space2)) {
        for (status in listOf(
            ThreadStatus("Working", Tone.Running, null), ThreadStatus("Needs you", Tone.NeedsYou, MousseIcons.question),
            ThreadStatus("Waiting", Tone.Neutral, MousseIcons.info), ThreadStatus("Paused", Tone.Warning, MousseIcons.info),
            ThreadStatus("Done", Tone.Success, MousseIcons.check), ThreadStatus("Failed", Tone.Danger, MousseIcons.alert),
        )) Row(verticalAlignment = Alignment.CenterVertically) {
            StatusMark(status)
            Spacer(Modifier.width(5.dp))
            Text(status.label, style = Mousse.type.footnote, color = status.tone.color())
        }
    }
}

private fun minutesAgo(minutes: Int): String =
    SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ssX", Locale.US).apply { timeZone = TimeZone.getTimeZone("UTC") }
        .format(Date(System.currentTimeMillis() - minutes * 60_000L))

/** Rows on one card surface (cardItems), then the same rows in a GroupCard. */
private fun LazyListScope.lists() {
    cardItems(listOf("computer", "bots", "thread"), key = { "card-$it" }) { row ->
        val c = Mousse.colors
        when (row) {
            "computer" -> ListRow(
                "Studio Mac", onClick = {}, leading = { IconTile(MousseIcons.computer) },
                detail = { StatusChip("Connected", Tone.Success) }, trailing = { Chevron() },
            )
            "bots" -> ListRow(
                "Bots", onClick = {}, leading = { IconTile(MousseIcons.mouse) },
                detail = { Text("Chat with this computer’s bots", style = Mousse.type.footnote, color = c.textSecondary) },
                trailing = { Chevron() },
            )
            else -> ListRow(
                "A row without art, whose title is long enough to wrap onto a second line",
                detail = {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        StatusMark(ThreadStatus("Working", Tone.Running, null))
                        Spacer(Modifier.width(5.dp))
                        Text("Working · ${relativeAge(minutesAgo(5))}", style = Mousse.type.footnote, color = c.textSecondary)
                    }
                },
            )
        }
    }
    item(key = "group-card") {
        Column(Modifier.padding(start = MousseTokens.space4, end = MousseTokens.space4, top = MousseTokens.space4)) {
            GroupCard {
                ListRow("In a GroupCard", leading = { IconTile(MousseIcons.folder, Mousse.colors.textSecondary) }, trailing = { Chevron() }, onClick = {})
                Hairline(inset = MousseTokens.space4)
                ListRow("Aged ${relativeAge(minutesAgo(60 * 26))}", leading = { IconTile(MousseIcons.chat, Mousse.colors.success) })
            }
        }
    }
}

@Composable
private fun States() = Column {
    StateView(
        MousseIcons.computer, "No paired computers",
        "Pair this phone with Mousse on your computer to open its threads here.", action = "Pair a computer",
    )
    StateView(MousseIcons.alert, "Couldn’t load threads.", tone = Tone.Danger, action = "Try again")
    StateView(MousseIcons.offline, "Offline", "The computer is asleep or off the network.", tone = Tone.Warning)
    StateView(
        MousseIcons.mouse, "With art", "A StateView can show any art in place of its icon.",
        art = { FaceView(galleryLayers("mousse", "idle"), galleryMousse, MousseTokens.faceHero) },
    )
    SkeletonRows(2)
    SkeletonRows(2, leading = false)
}

@Composable
private fun Progress() = Padded {
    val c = Mousse.colors
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MousseTokens.space4)) {
        Spinner()
        Spinner(20.dp, c.accent)
        WorkingDots()
        WorkingDots(c.textSecondary)
    }
    ShimmerText("Working…", Mousse.type.callout, c.textSecondary)
}

@Composable
private fun Surfaces() = Padded {
    val c = Mousse.colors
    Box(Modifier.fillMaxWidth().heightIn(min = 64.dp).lit(MousseShapes.card).padding(MousseTokens.space4)) {
        Text("Card (lit)", style = Mousse.type.body, color = c.text)
    }
    Box(Modifier.fillMaxWidth().litCard().padding(MousseTokens.space4)) {
        Text("litCard()", style = Mousse.type.body, color = c.text)
    }
    Box(Modifier.fillMaxWidth().heightIn(min = 56.dp).lit(MousseShapes.composer, kind = LitKind.Composer).padding(MousseTokens.space4)) {
        Text("Composer", style = Mousse.type.body, color = c.placeholder)
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MousseTokens.space3)) {
        Box(Modifier.lit(MousseShapes.pill, kind = LitKind.Pill).padding(horizontal = 14.dp, vertical = 8.dp)) {
            Text("Pill", style = Mousse.type.subhead, color = c.text)
        }
        Box(
            Modifier.size(MousseTokens.sendButton).clip(CircleShape).background(sendBrush()),
            contentAlignment = Alignment.Center,
        ) { Icon(MousseIcons.send, c.onAccent, size = 18.dp) }
        Caption("sendBrush()")
    }
    Box(
        Modifier.fillMaxWidth().heightIn(min = MousseTokens.touch).selectedBand(MousseShapes.control)
            .padding(horizontal = MousseTokens.space3, vertical = 12.dp),
    ) { Text("Selected band", style = Mousse.type.body, color = c.text) }
}

/** The detail panel's parts: the sliding page (swipe left on the box), section tabs, share bars, a tree, pictures. */
@Composable
private fun DetailPanels() {
    val c = Mousse.colors
    val context = LocalContext.current
    val picture = remember { context.assets.open("demo/browser/browser-1.jpg").use { BitmapFactory.decodeStream(it) } }
    val panel = rememberDetailPanelState()
    val scope = rememberCoroutineScope()
    var tab by remember { mutableStateOf(0) }
    var open by remember { mutableStateOf(setOf("one")) }
    val animated = !Mousse.reduceMotion
    Column(verticalArrangement = Arrangement.spacedBy(MousseTokens.space2)) {
        Padded { Caption("DetailPanelHost: swipe left on the box, or tap Open; swipe right or Back closes it") }
        DetailPanelHost(
            panel, Modifier.padding(horizontal = MousseTokens.space4).height(180.dp).clip(MousseShapes.card),
            panel = {
                Column {
                    SectionTabs(listOf("Now", "Browser", "Limits", "Settings", "About"), tab, { tab = it })
                    Text("Panel: ${listOf("Now", "Browser", "Limits", "Settings", "About")[tab]}", style = Mousse.type.body,
                        color = c.text, modifier = Modifier.padding(MousseTokens.space4))
                }
            },
        ) {
            Box(Modifier.fillMaxSize().background(c.elevated).detailPanelSwipe(panel, scope, opens = true, animated = animated), contentAlignment = Alignment.Center) {
                MousseButton("Open", { scope.launch { panel.open(animated) } })
            }
        }
        Padded { Caption("UsageBar: left, low, nearly out, and a share used") }
        UsageBar("5-hour", 62, detail = "Resets in 2 h")
        UsageBar("Weekly", 24, detail = "Resets Monday")
        UsageBar("Opus weekly", 6)
        UsageBar("Context", 45, leftLabel = "used", rising = true, detail = "90,000 of 200,000")
        Padded { Caption("TreeRow: nested four deep, then the indent stops") }
        for ((id, depth, title) in listOf(Triple("one", 0, "Write the release notes"), Triple("two", 1, "Check the changelog"),
            Triple("three", 2, "Read the diff"), Triple("four", 3, "Count the commits"), Triple("five", 4, "List the authors"),
            Triple("six", 5, "Sort them"))) {
            TreeRow(
                title, depth, detail = { Text("Working · 4 min", style = Mousse.type.footnote, color = c.textSecondary) },
                dot = if (depth % 2 == 0) c.running else c.success,
                expanded = open.contains(id), onExpand = { open = if (id in open) open - id else open + id }, onClick = {},
            )
        }
        Padded {
            Caption("ZoomableFrame: pinch or double-tap")
            ZoomableFrame(picture, "A browser picture")
            Caption("PictureWindow: drag it to a corner")
        }
        Box(Modifier.fillMaxWidth().height(260.dp).padding(horizontal = MousseTokens.space4).clip(MousseShapes.card).background(c.sunken)) {
            PictureWindow(
                "Release notes · GitHub", picture, live = true, description = "A browser, live", openLabel = "Open",
                closeLabel = "Close", open = {}, close = {}, modifier = Modifier.padding(12.dp),
            )
        }
    }
}

@Composable
private fun GallerySheet(dismiss: () -> Unit) {
    var choice by remember { mutableStateOf("Fast") }
    MousseSheet("Pick a model", dismiss, subtitle = "ChoiceRows and SheetNotes on the lit sheet") {
        ChoiceRow("Fast", { choice = "Fast" }, detail = "Quick answers", selected = choice == "Fast", icon = MousseIcons.sparkle)
        ChoiceRow("Thorough", { choice = "Thorough" }, detail = "Slower and more careful", selected = choice == "Thorough", icon = MousseIcons.code)
        ChoiceRow("Unavailable", {}, detail = "Disabled", enabled = false, icon = MousseIcons.lock)
        SheetNote("A quiet note inside a sheet.")
        SheetNote("A refusal, in the danger tone.", tone = Tone.Danger)
    }
}

private val galleryMousse by lazy {
    FaceLook.parse("""{"kind":"mousse","colour":"purple","accessory":"headphones","eyeColour":"white"}""", "idle")
}
private val galleryMouse by lazy { FaceLook.parse("""{"kind":"mouse","colour":"teal","accessory":"glasses"}""", "idle") }

/** The layers for a look and state; the happy pose is shown through `happy`, which swaps idle layers for happy ones. */
private fun galleryLayers(kind: String, state: String): List<String> {
    val s = if (state == "happy") "idle" else state
    return if (kind == "mousse") listOf("mousse-$s-body-purple.webp", "mousse-$s-acc-headphones.webp", "mousse-$s-eyes-round-white.webp")
    else listOf("mouse-$s-body-teal.webp", "mouse-$s-eyes-dot.webp", "mouse-$s-acc-glasses.webp")
}

@Composable
private fun Faces() = Padded {
    val mousse = galleryMousse
    val mouse = galleryMouse
    for ((title, kind, flat) in listOf(
        Triple("Mousse, layers", "mousse", false), Triple("Mouse, layers", "mouse", false),
        Triple("Mousse, flat", "mousse", true), Triple("Mouse, flat", "mouse", true),
    )) {
        Caption(title)
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            faceStates.forEachIndexed { index, state ->
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    val look = (if (kind == "mousse") mousse else mouse).copy(state = state)
                    FaceView(
                        if (flat) emptyList() else galleryLayers(kind, state), look, MousseTokens.faceList,
                        seed = index, label = "$title, $state", happy = state == "happy",
                    )
                    Caption(state.replace('_', ' '))
                }
            }
        }
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MousseTokens.space4)) {
        FaceView(galleryLayers("mousse", "idle"), mousse, MousseTokens.faceHero, label = "Hero face")
        Column {
            Caption("faceHero, live")
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MousseTokens.space2)) {
                FaceView(galleryLayers("mouse", "working"), mouse, MousseTokens.faceMessage, motion = FaceMotion.Blink)
                Caption("Blink")
                FaceView(galleryLayers("mouse", "working"), mouse, MousseTokens.faceMessage, motion = FaceMotion.Still)
                Caption("Still")
            }
        }
    }
}

@Composable
private fun TypeScale() = Padded {
    val t = Mousse.type
    val c = Mousse.colors
    for ((name, style) in listOf(
        "largeTitle" to t.largeTitle, "title" to t.title, "headline" to t.headline, "rowTitle" to t.rowTitle,
        "body" to t.body, "bodyStrong" to t.bodyStrong, "callout" to t.callout, "subhead" to t.subhead,
        "footnote" to t.footnote, "caption" to t.caption, "code" to t.code, "codeSmall" to t.codeSmall,
    )) Text(name, style = style, color = c.text)
}

/** The home's parts (MousseHome.kt): title bar, chips, rows in each state, tiles, badges, meters, the New button, tabs. */
@Composable
private fun Home() = Column(verticalArrangement = Arrangement.spacedBy(MousseTokens.space2)) {
    var chip by remember { mutableStateOf("all") }
    var tab by remember { mutableStateOf("threads") }
    val now = rememberNow()
    HomeTitleBar("Mousse") { IconButton(MousseIcons.settings, "Settings", {}, tint = Mousse.colors.text) }
    FilterChipRow(
        listOf(FilterChip("all", "All"), FilterChip("unread", "Unread", 3), FilterChip("working", "Working", 1200), FilterChip("p", "mousse-mobile")),
        chip, { chip = it },
    )
    ArchivedRow(4, {})
    ChatRow("A thread", avatar = { ProjectAvatar("MM", 4) }, time = ageOf(now - 120_000, now), line = { RowLine("mousse-mobile · Studio Mac") }, onClick = {})
    ChatRow("Unread, pinned", avatar = { ProjectAvatar("MN", 0) }, time = ageOf(now - 60_000, now), timeAccent = true,
        line = { StatusMark(ThreadStatus("Done", Tone.Success, MousseIcons.check)); RowLine(" Done · mousse-net") },
        trailing = { Icon(MousseIcons.pin, Mousse.colors.textMuted, size = 14.dp); UnreadBadge(2) }, onClick = {})
    ChatRow("Selected", avatar = { ProjectAvatar("DA", 2) }, time = ageOf(now - 3_600_000, now), line = { RowLine("dashboard") }, selected = true, onClick = {})
    ChatRow("No project, offline", avatar = { ProjectAvatar("", null) }, time = ageOf(now - 3 * 86_400_000L, now), line = { RowLine("Home server") }, dimmed = true, onClick = {})
    Padded {
        Caption("Project tiles in the six hues, and no project")
        Row(horizontalArrangement = Arrangement.spacedBy(MousseTokens.space2)) {
            for (hue in 0 until 6) ProjectAvatar(listOf("MO", "MN", "MM", "DA", "BL", "TP")[hue], hue, 40.dp)
            ProjectAvatar("", null, 40.dp)
        }
        Caption("Unread badges")
        Row(horizontalArrangement = Arrangement.spacedBy(MousseTokens.space2), verticalAlignment = Alignment.CenterVertically) {
            UnreadBadge(1); UnreadBadge(12); UnreadBadge(1500); UnreadBadge(null)
        }
        Caption("Share left: plenty, low, nearly out")
        ShareMeter(80.0); ShareMeter(20.0); ShareMeter(5.0)
        Caption("Times: ${agoWords(now - 300_000, now)}, resets ${untilWords(now + 7_200_000, now)}, working ${spanOf(now - 720_000, now)}")
    }
    SelectionBar(2, {}) { IconButton(MousseIcons.pin, "Pin", {}); IconButton(MousseIcons.archive, "Archive", {}) }
    Box(Modifier.fillMaxWidth().padding(MousseTokens.space4), contentAlignment = Alignment.CenterEnd) { MousseFab(MousseIcons.plus, "New thread", {}) }
    BottomTabs(
        listOf(HomeTab("threads", "Threads", MousseIcons.chat, 4), HomeTab("bots", "Bots", MousseIcons.mouse, 3), HomeTab("usage", "Usage", MousseIcons.gauge)),
        tab, { tab = it },
    )
    BrandEmpty("What should we build?", "Start a thread in any project on any of your computers.", action = "New thread")
}

/**
 * Message actions (MessageActions.kt): the selection bar with one and several messages and its menu, the quoted
 * message above the composer, a reply's quote in the transcript, the Read aloud bar, and a message that a swipe to
 * the right quotes.
 */
@Composable
private fun MessageActionParts() = Column(verticalArrangement = Arrangement.spacedBy(MousseTokens.space2)) {
    val tint = Mousse.colors.text
    val more = listOf(BarAction(MousseIcons.textSelect, "Select text") {})
    SelectionBar(1, {}, overflow = more) {
        IconButton(MousseIcons.reply, "Reply", {}, tint = tint)
        IconButton(MousseIcons.copy, "Copy", {}, tint = tint)
        IconButton(MousseIcons.speaker, "Read aloud", {}, tint = tint)
        IconButton(MousseIcons.share, "Share", {}, tint = tint)
    }
    SelectionBar(3, {}) {
        IconButton(MousseIcons.copy, "Copy", {}, tint = tint)
        IconButton(MousseIcons.share, "Share", {}, tint = tint)
    }
    SelectionBar(0, {}, title = "Select text", closeLabel = "Done") {}
    Padded {
        MessageComposer(TextFieldValue("Yes, the second one"), {}, action = { SendButton(SendButtonKind.Send, true, false, {}) },
            top = { ReplyPreviewBar("Replying to Plusie’s message", "Both builds passed. Android took 6 minutes, iOS 9.", {}) })
        ReplyQuote("Plusie", "Both builds passed. Android took 6 minutes, iOS 9.", onClick = {})
        ReplyQuote(null, "The Android half could move to CI later.", onClick = {})
        ReplyQuote(null, "This message was removed.")
        Caption("Swipe the message right to reply")
    }
    var replies by remember { mutableStateOf(0) }
    SwipeToReply(enabled = true, onReply = { replies++ }) {
        Text(if (replies == 0) "A message to swipe" else "Replied $replies times", style = Mousse.type.body, color = tint,
            modifier = Modifier.fillMaxWidth().padding(MousseTokens.space4))
    }
    SpeechBar("Three things: the NDK and a JDK on the runner…", true, {}, {})
    SpeechBar("Three things: the NDK and a JDK on the runner…", false, {}, {})
}
