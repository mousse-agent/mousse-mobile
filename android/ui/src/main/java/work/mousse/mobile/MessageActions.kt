package work.mousse.mobile

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitHorizontalTouchSlopOrCancellation
import androidx.compose.foundation.gestures.horizontalDrag
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerId
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.ClipboardManager
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalTextToolbar
import androidx.compose.ui.platform.TextToolbar
import androidx.compose.ui.platform.TextToolbarStatus
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/** One action of a bar or its overflow menu: an icon, the words for it, and what it does. */
class BarAction(val icon: MousseIcon, val label: String, val enabled: Boolean = true, val onClick: () -> Unit)

/** The `⋯` button of a bar: its less common actions in a menu. */
@Composable
fun OverflowActions(actions: List<BarAction>, tint: androidx.compose.ui.graphics.Color = Mousse.colors.text) {
    if (actions.isEmpty()) return
    var open by remember { mutableStateOf(false) }
    val c = Mousse.colors
    Box {
        IconButton(MousseIcons.more, "More", { open = true }, tint = tint)
        DropdownMenu(open, { open = false }, containerColor = c.elevated) {
            for (action in actions) {
                DropdownMenuItem(
                    text = { Text(action.label, style = Mousse.type.body, color = if (action.enabled) c.text else c.textMuted) },
                    leadingIcon = { Icon(action.icon, if (action.enabled) c.textSecondary else c.textMuted, size = 20.dp) },
                    enabled = action.enabled,
                    onClick = {
                        open = false
                        action.onClick()
                    },
                )
            }
        }
    }
}

/**
 * Quick reactions over a selected message, as a chat app's long-press row: a few emoji, the ones already yours lit, and
 * [onMore] for any other.
 */
@Composable
fun QuickReactions(
    emoji: List<String>,
    onPick: (String) -> Unit,
    modifier: Modifier = Modifier,
    mine: Set<String> = emptySet(),
    onMore: (() -> Unit)? = null,
) {
    val c = Mousse.colors
    Row(
        modifier.lit(MousseShapes.pill, c.elevated, LitKind.Pill).clip(MousseShapes.pill).padding(horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        for (item in emoji) {
            val on = item in mine
            Box(
                Modifier.size(MousseTokens.touch).padding(4.dp).clip(CircleShape)
                    .background(if (on) c.accentTint else androidx.compose.ui.graphics.Color.Transparent)
                    .clickable(role = Role.Button, onClickLabel = if (on) "Remove your reaction $item" else "React $item") { onPick(item) }
                    .semantics { contentDescription = item; selected = on },
                contentAlignment = Alignment.Center,
            ) { Text(item, fontSize = 24.sp) }
        }
        if (onMore != null) IconButton(MousseIcons.plus, "More reactions", onMore, tint = c.textSecondary)
    }
}

/**
 * Every reaction a message offers, as desktop's grid after "More reactions": [columns] to a row, the one already yours
 * lit.
 */
@Composable
fun ReactionGrid(emoji: List<String>, onPick: (String) -> Unit, modifier: Modifier = Modifier, mine: Set<String> = emptySet(), columns: Int = 8) {
    val c = Mousse.colors
    Column(modifier.lit(MousseShapes.card, c.elevated, LitKind.Card).clip(MousseShapes.card).padding(6.dp)
        .semantics { contentDescription = "Reactions" }) {
        for (row in emoji.chunked(columns)) {
            Row {
                for (item in row) {
                    val on = item in mine
                    Box(
                        Modifier.size(38.dp).padding(2.dp).clip(CircleShape)
                            .background(if (on) c.accentTint else androidx.compose.ui.graphics.Color.Transparent)
                            .clickable(role = Role.Button, onClickLabel = if (on) "Remove your reaction $item" else "React $item") { onPick(item) }
                            .semantics { contentDescription = item; selected = on },
                        contentAlignment = Alignment.Center,
                    ) { Text(item, fontSize = 22.sp) }
                }
            }
        }
    }
}

/** A reaction under a message: the emoji, how many gave it, and whether you are one of them. */
class ReactionChipItem(val emoji: String, val count: Int, val mine: Boolean, val pending: Boolean = false)

/** Reactions under a message as small chips. A tap on your own takes it back; a tap on another's adds yours. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ReactionChips(chips: List<ReactionChipItem>, onToggle: (String) -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    if (chips.isEmpty()) return
    val c = Mousse.colors
    FlowRow(modifier, horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        for (chip in chips) {
            Row(
                Modifier.heightIn(min = 32.dp).clip(MousseShapes.pill)
                    .background(if (chip.mine) c.accentTint else c.pressed)
                    .then(if (chip.mine) Modifier.border(1.dp, c.accent.fade(0.5f), MousseShapes.pill) else Modifier)
                    .clickable(enabled = enabled, role = Role.Button,
                        onClickLabel = if (chip.mine) "Remove your reaction ${chip.emoji}" else "React ${chip.emoji}") { onToggle(chip.emoji) }
                    .semantics { contentDescription = if (chip.mine) "Your reaction ${chip.emoji}" else chip.emoji }
                    .graphicsLayer { alpha = if (chip.pending) 0.6f else 1f }
                    .padding(horizontal = 9.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(chip.emoji, fontSize = 15.sp)
                if (chip.count > 1) {
                    Spacer(Modifier.width(4.dp))
                    Text(chip.count.toString(), style = Mousse.type.caption, color = if (chip.mine) c.accentText else c.textSecondary)
                }
            }
        }
    }
}

/** The quoted message above the composer's field while you reply: who wrote it, a line of it, and close. */
@Composable
fun ReplyPreviewBar(title: String, snippet: String, onClose: () -> Unit, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    Row(
        modifier.fillMaxWidth().padding(start = 10.dp, end = 2.dp, top = 6.dp).height(IntrinsicSize.Min)
            .semantics(mergeDescendants = true) { },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.width(3.dp).fillMaxHeight().padding(vertical = 2.dp).clip(MousseShapes.pill).background(c.accent))
        Spacer(Modifier.width(8.dp))
        Icon(MousseIcons.reply, c.accentText, size = 16.dp)
        Spacer(Modifier.width(6.dp))
        Column(Modifier.weight(1f).padding(vertical = 4.dp)) {
            Text(title, style = Mousse.type.caption, color = c.accentText, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(snippet, style = Mousse.type.footnote, color = c.textSecondary, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        IconButton(MousseIcons.close, "Cancel reply", onClose, iconSize = 18.dp)
    }
}

/**
 * A reply's quote in the transcript: who was quoted (when known) and a line of it. A tap goes to the quoted message.
 */
@Composable
fun ReplyQuote(title: String?, snippet: String, modifier: Modifier = Modifier, onClick: (() -> Unit)? = null) {
    val c = Mousse.colors
    Row(
        modifier.clip(MousseShapes.small).background(c.pressed).height(IntrinsicSize.Min)
            .then(if (onClick != null) Modifier.clickable(role = Role.Button, onClickLabel = "Show the quoted message", onClick = onClick) else Modifier),
    ) {
        Box(Modifier.width(3.dp).fillMaxHeight().background(c.accent))
        Row(Modifier.padding(horizontal = 10.dp, vertical = 6.dp)) {
            Icon(MousseIcons.reply, c.accentText, size = 14.dp, modifier = Modifier.padding(top = 2.dp, end = 6.dp))
            Column {
                if (title != null) Text(title, style = Mousse.type.caption, color = c.accentText, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(snippet, style = Mousse.type.footnote, color = c.textSecondary, maxLines = 3, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/** What the phone's own voice reads: which message, pause or go on, and stop. */
@Composable
fun SpeechBar(title: String, speaking: Boolean, onPauseResume: () -> Unit, onStop: () -> Unit, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    Row(
        modifier.fillMaxWidth().background(c.chrome).padding(start = MousseTokens.space4, end = 4.dp).heightIn(min = 52.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(MousseIcons.speaker, c.accentText, size = 18.dp)
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f)) {
            Text(if (speaking) "Reading aloud" else "Paused", style = Mousse.type.caption, color = c.textSecondary)
            Text(title, style = Mousse.type.subhead, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        IconButton(if (speaking) MousseIcons.pause else MousseIcons.play, if (speaking) "Pause" else "Resume", onPauseResume, tint = c.text)
        IconButton(MousseIcons.close, "Stop reading", onStop, tint = c.text)
    }
}

/** Pointers that went down on something that scrolls sideways (a code block, a table), which a swipe to reply leaves alone. */
class SideScrollGuard {
    internal var pointer: PointerId? = null
}

val LocalSideScrollGuard = staticCompositionLocalOf<SideScrollGuard?> { null }

/** Marks content that scrolls sideways, so a swipe that starts on it scrolls it instead of starting a reply. */
@Composable
fun Modifier.scrollsSideways(): Modifier {
    val guard = LocalSideScrollGuard.current ?: return this
    return pointerInput(guard) {
        awaitEachGesture { guard.pointer = awaitFirstDown(requireUnconsumed = false).id }
    }
}

/** How far a message moves before a swipe counts as Reply. */
private val ReplyDistance = 64.dp

/**
 * A message that a swipe to the right quotes in a reply: it follows the finger, a reply arrow shows behind it, a haptic
 * tick says the swipe counts, and letting go past it calls [onReply]. A swipe to the left is left to the screen (a bot
 * chat's panel), and one that starts on a code block or table scrolls that.
 */
@Composable
fun SwipeToReply(enabled: Boolean, onReply: () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val guard = remember { SideScrollGuard() }
    val offset = remember { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val haptics = LocalHapticFeedback.current
    val reply by rememberUpdatedState(onReply)
    val reach = with(LocalDensity.current) { ReplyDistance.toPx() }
    val c = Mousse.colors
    Box(
        modifier.then(
            if (!enabled) Modifier else Modifier.pointerInput(guard, reach) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    var ticked = false
                    val start = awaitHorizontalTouchSlopOrCancellation(down.id) { change, over ->
                        val moved = change.position - down.position
                        if (guard.pointer != down.id && over > 0 && abs(moved.x) > abs(moved.y) * 1.5f) change.consume()
                    } ?: return@awaitEachGesture
                    var x = (start.position.x - down.position.x).coerceAtLeast(0f)
                    scope.launch { offset.snapTo(x * 0.6f) }
                    horizontalDrag(start.id) { change ->
                        x = (x + change.positionChange().x).coerceAtLeast(0f)
                        // It moves less than the finger past the mark, as a pull does.
                        val shown = if (x * 0.6f < reach) x * 0.6f else reach + (x * 0.6f - reach) * 0.25f
                        scope.launch { offset.snapTo(shown) }
                        if (!ticked && shown >= reach) {
                            ticked = true
                            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                        }
                        if (ticked && shown < reach * 0.8f) ticked = false
                        change.consume()
                    }
                    if (ticked) reply()
                    scope.launch { offset.animateTo(0f, tween(180)) }
                }
            },
        ),
    ) {
        if (offset.value > 1f) {
            val shown = (offset.value / reach).coerceIn(0f, 1f)
            Box(
                Modifier.align(Alignment.CenterStart).padding(start = 12.dp)
                    .graphicsLayer { alpha = shown; scaleX = 0.6f + 0.4f * shown; scaleY = 0.6f + 0.4f * shown }
                    .size(32.dp).clip(CircleShape).background(c.pressed),
                contentAlignment = Alignment.Center,
            ) { Icon(MousseIcons.reply, c.text, size = 18.dp) }
        }
        Box(Modifier.offset { IntOffset(offset.value.roundToInt(), 0) }) {
            CompositionLocalProvider(LocalSideScrollGuard provides guard) { content() }
        }
    }
}

/**
 * A message row that a long press selects, and a tap adds to or takes out of the selection while one is open. A selected
 * row is a filled band across the screen.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Modifier.selectableMessage(selected: Boolean, selecting: Boolean, onSelect: () -> Unit, enabled: Boolean = true): Modifier {
    val c = Mousse.colors
    if (!enabled) return this
    return this.background(if (selected) c.accentTint else androidx.compose.ui.graphics.Color.Transparent)
        .combinedClickable(
            interactionSource = remember { MutableInteractionSource() },
            indication = null,
            onClickLabel = if (selecting) (if (selected) "Unselect message" else "Select message") else null,
            onLongClickLabel = "Select message",
            onClick = { if (selecting) onSelect() },
            onLongClick = onSelect,
        )
        .semantics { this.selected = selected }
}

/**
 * One message's words with the system's selection handles across all its paragraphs and code. Its menu offers Copy,
 * Select all and Reply with quote, which hands [onQuote] only the selected words.
 */
@Composable
fun SelectableText(onQuote: (String) -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val system = LocalClipboardManager.current
    val quote by rememberUpdatedState(onQuote)
    val toolbar = remember { QuoteToolbar() }
    val clipboard = remember(system) {
        object : ClipboardManager {
            override fun setText(annotatedString: AnnotatedString) {
                if (toolbar.quoting) {
                    toolbar.quoting = false
                    quote(annotatedString.text)
                } else {
                    system.setText(annotatedString)
                }
            }

            override fun getText(): AnnotatedString? = system.getText()
            override fun hasText(): Boolean = system.hasText()
        }
    }
    CompositionLocalProvider(LocalTextToolbar provides toolbar, LocalClipboardManager provides clipboard) {
        Box(modifier) {
            SelectionContainer { content() }
            toolbar.shown?.let { menu -> SelectionMenu(menu, toolbar) }
        }
    }
}

private class SelectionMenuState(val rect: Rect, val copy: (() -> Unit)?, val selectAll: (() -> Unit)?)

private class QuoteToolbar : TextToolbar {
    var shown by mutableStateOf<SelectionMenuState?>(null)
    var quoting = false

    override val status: TextToolbarStatus get() = if (shown != null) TextToolbarStatus.Shown else TextToolbarStatus.Hidden

    override fun hide() {
        shown = null
    }

    override fun showMenu(
        rect: Rect,
        onCopyRequested: (() -> Unit)?,
        onPasteRequested: (() -> Unit)?,
        onCutRequested: (() -> Unit)?,
        onSelectAllRequested: (() -> Unit)?,
    ) {
        shown = SelectionMenuState(rect, onCopyRequested, onSelectAllRequested)
    }
}

@Composable
private fun SelectionMenu(menu: SelectionMenuState, toolbar: QuoteToolbar) {
    val c = Mousse.colors
    val gap = with(LocalDensity.current) { 8.dp.roundToPx() }
    val place = remember(menu.rect) {
        object : PopupPositionProvider {
            override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
                val left = anchorBounds.left + menu.rect.center.x.roundToInt() - popupContentSize.width / 2
                val above = anchorBounds.top + menu.rect.top.roundToInt() - popupContentSize.height - gap
                val below = anchorBounds.top + menu.rect.bottom.roundToInt() + gap * 4
                val y = if (above > 0) above else below
                return IntOffset(left.coerceIn(0, (windowSize.width - popupContentSize.width).coerceAtLeast(0)), y)
            }
        }
    }
    Popup(popupPositionProvider = place, properties = PopupProperties(focusable = false)) {
        Row(Modifier.lit(MousseShapes.pill, c.elevated, LitKind.Pill).clip(MousseShapes.pill).padding(horizontal = 4.dp)) {
            menu.copy?.let { copy ->
                MenuWord("Copy") { copy(); toolbar.hide() }
                MenuWord("Reply with quote") {
                    toolbar.quoting = true
                    copy()
                    toolbar.quoting = false
                    toolbar.hide()
                }
            }
            menu.selectAll?.let { all -> MenuWord("Select all") { all() } }
        }
    }
}

@Composable
private fun MenuWord(text: String, onClick: () -> Unit) {
    Text(
        text, style = Mousse.type.subhead, color = Mousse.colors.text,
        modifier = Modifier.heightIn(min = 44.dp).clip(MousseShapes.pill).clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 12.dp),
    )
}
