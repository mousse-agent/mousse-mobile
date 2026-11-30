package work.mousse.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import kotlin.math.roundToInt
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** One row of a composer's suggestion list: what someone picks after typing `/` or `@`. */
@Immutable
data class Suggestion(
    /** Stable across refreshes; used as the list key. */
    val key: String,
    /** What the row is called, written as it is typed (`/steer`, `@review`, `src/app.ts`). */
    val title: String,
    /** One line on what it does. */
    val detail: String? = null,
    val icon: MousseIcon,
    /** What to type after it, shown after the title (`<prompt>`). */
    val hint: String? = null,
    /** A short tag at the end of the row, such as where a skill comes from. */
    val badge: String? = null,
    /** The icon tile's colour; the accent when null. */
    val tint: Color? = null,
)

/** A titled run of rows; a null title shows the rows without a heading. */
@Immutable
data class SuggestionSection(val title: String?, val items: List<Suggestion>)

private val PanelShape = RoundedCornerShape(MousseTokens.radiusComposer)

/**
 * The list that opens above a composer while `/` or `@` is typed, WhatsApp's mention list in Mousse's look: a raised
 * card docked on the composer (and so on the keyboard), grouped rows with an icon tile, the name, the one-line
 * description and a 56dp touch target. It scrolls inside [maxHeight]; place it with [AboveComposer] so it gets the room
 * there is. With no rows it shows [note] (an empty result or a failure) or, while [loading], a spinner line.
 */
@Composable
fun ComposerSuggestions(
    sections: List<SuggestionSection>,
    onPick: (Suggestion) -> Unit,
    modifier: Modifier = Modifier,
    label: String = "Suggestions",
    loading: Boolean = false,
    note: String? = null,
    noteTone: Tone = Tone.Neutral,
    maxHeight: Dp = 312.dp,
) {
    val c = Mousse.colors
    val empty = sections.all { it.items.isEmpty() }
    Column(
        modifier.fillMaxWidth()
            .lit(PanelShape, c.raised, LitKind.Sheet)
            .clip(PanelShape)
            .semantics { contentDescription = label },
    ) {
        if (empty) {
            Row(
                Modifier.fillMaxWidth().heightIn(min = MousseTokens.touch).padding(horizontal = MousseTokens.space4),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (loading) {
                    Spinner(14.dp, c.textSecondary)
                    Spacer(Modifier.width(MousseTokens.space2))
                }
                Text(
                    note ?: if (loading) "Loading…" else "Nothing matches",
                    style = Mousse.type.callout,
                    color = if (note != null) noteTone.color() else c.textSecondary,
                )
            }
            return@Column
        }
        // With room for about one row (typing in landscape) the rows go without headings.
        val headings = maxHeight >= 120.dp
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = maxHeight.coerceAtLeast(56.dp)).padding(vertical = if (headings) 6.dp else 0.dp)) {
            for (section in sections) {
                if (section.items.isEmpty()) continue
                section.title?.takeIf { headings }?.let { title ->
                    item(key = "section:$title") {
                        Text(
                            title, style = Mousse.type.caption, color = c.textSecondary,
                            modifier = Modifier.padding(start = MousseTokens.space4, end = MousseTokens.space4, top = 8.dp, bottom = 2.dp)
                                .semantics { heading() },
                        )
                    }
                }
                items(section.items, key = { "${section.title}:${it.key}" }) { item -> SuggestionRow(item) { onPick(item) } }
            }
            if (note != null) item(key = "note") {
                Text(note, style = Mousse.type.footnote, color = noteTone.color(),
                    modifier = Modifier.padding(horizontal = MousseTokens.space4, vertical = 6.dp))
            }
        }
    }
}

@Composable
private fun SuggestionRow(item: Suggestion, pick: () -> Unit) {
    val c = Mousse.colors
    val spoken = listOfNotNull(item.title, item.hint, item.detail, item.badge).joinToString(", ")
    Row(
        Modifier.fillMaxWidth()
            .heightIn(min = 56.dp)
            .clickable(role = Role.Button, onClick = pick)
            .semantics(mergeDescendants = true) { contentDescription = spoken }
            .padding(horizontal = MousseTokens.space3, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconTile(item.icon, item.tint ?: c.accentText, size = 36.dp)
        Spacer(Modifier.width(MousseTokens.space3))
        Column(Modifier.weight(1f)) {
            Text(
                buildAnnotatedString {
                    append(item.title)
                    item.hint?.let { withStyle(SpanStyle(color = c.textMuted)) { append("  $it") } }
                },
                style = Mousse.type.subhead, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            if (!item.detail.isNullOrBlank()) {
                Text(item.detail, style = Mousse.type.footnote, color = c.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        item.badge?.let {
            Spacer(Modifier.width(MousseTokens.space2))
            Text(it, style = Mousse.type.caption, color = c.textMuted, maxLines = 1)
        }
    }
}

/**
 * A one-line reminder above a composer of what to type next for a picked command (`/steer  <prompt>` and what it
 * does), with a button to drop the command. It sits where [ComposerSuggestions] was.
 */
@Composable
fun ComposerHint(item: Suggestion, onDismiss: () -> Unit, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    Row(
        modifier.fillMaxWidth()
            .clip(MousseShapes.pill)
            // Solid underneath: it floats over the transcript.
            .background(c.raised)
            .background(c.accentTint)
            .padding(start = MousseTokens.space3)
            .semantics(mergeDescendants = true) {
                contentDescription = listOfNotNull(item.title, item.hint, item.detail).joinToString(", ")
            },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(item.icon, c.accentText, size = 16.dp)
        Spacer(Modifier.width(MousseTokens.space2))
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(color = c.accentText)) { append(item.title) }
                item.hint?.let { withStyle(SpanStyle(color = c.text)) { append("  $it") } }
                item.detail?.let { withStyle(SpanStyle(color = c.textSecondary)) { append("  ·  $it") } }
            },
            style = Mousse.type.footnote, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f),
        )
        IconButton(MousseIcons.close, "Remove ${item.title}", onDismiss, iconSize = 15.dp)
    }
}

/**
 * A small button for a composer's control row that opens a suggestion list, such as `/` for commands, so nobody has
 * to find the key. Shown pressed while its list is open.
 */
@Composable
fun ComposerListButton(icon: MousseIcon, label: String, open: Boolean, onClick: () -> Unit, enabled: Boolean = true) {
    val c = Mousse.colors
    Box(
        Modifier.heightIn(min = MousseTokens.touch)
            .clip(MousseShapes.pill)
            .clickable(enabled = enabled, role = Role.Button, onClickLabel = label, onClick = onClick)
            .semantics { contentDescription = label; selected = open }
            .padding(horizontal = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier.clip(MousseShapes.pill).background(if (open) c.accentTint else Color.Transparent).padding(4.dp),
            contentAlignment = Alignment.Center,
        ) {
            Icon(icon, if (open) c.accentText else c.textSecondary.fade(if (enabled) 1f else 0.5f), size = 18.dp)
        }
    }
}

/**
 * Draws [content] in a layer whose bottom sits where this is placed (on top of a composer), over the transcript rather
 * than pushing it, so the composer and the keyboard stay put. [content] gets the room between there and the status bar:
 * a few rows in portrait, about one while typing in landscape. The layer never takes focus, so the keyboard stays.
 */
@Composable
fun AboveComposer(modifier: Modifier = Modifier, content: @Composable (room: Dp) -> Unit) {
    val density = LocalDensity.current
    var width by remember { mutableIntStateOf(0) }
    var top by remember { mutableIntStateOf(0) }
    val topInset = WindowInsets.statusBars.getTop(density)
    Box(modifier.fillMaxWidth().height(0.dp).onGloballyPositioned {
        width = it.size.width
        top = it.positionInWindow().y.roundToInt()
    })
    if (width == 0) return
    val room = with(density) { (top - topInset).coerceAtLeast(0).toDp() } - MousseTokens.space2
    Popup(popupPositionProvider = AboveAnchor, properties = PopupProperties(focusable = false, clippingEnabled = false)) {
        Box(Modifier.width(with(density) { width.toDp() })) { content(room) }
    }
}

private object AboveAnchor : PopupPositionProvider {
    override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize) =
        IntOffset(anchorBounds.left, anchorBounds.top - popupContentSize.height)
}
