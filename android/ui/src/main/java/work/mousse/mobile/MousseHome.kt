package work.mousse.mobile

import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay

/*
 * The home's building blocks, on the design tokens: a title bar, filter chips, chat-style rows with a round avatar,
 * an unread badge, the Archived row, the floating New button, the bottom tabs and a selection bar. Screens compose
 * these; none of them knows about computers or the core.
 */

/** The home's top bar: the app's name large on the left, actions on the right (Settings last, at the top right). */
@Composable
fun HomeTitleBar(title: String, modifier: Modifier = Modifier, actions: @Composable RowScope.() -> Unit = {}) {
    Row(
        modifier.fillMaxWidth().background(Mousse.colors.canvas)
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top))
            .padding(start = MousseTokens.space4 + 4.dp, end = 4.dp, top = 6.dp, bottom = 2.dp)
            .heightIn(min = 56.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            title, style = Mousse.type.largeTitle.copy(fontSize = 26.sp, lineHeight = 32.sp, fontWeight = FontWeight.SemiBold),
            color = Mousse.colors.text, maxLines = 1, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f).semantics { heading() },
        )
        actions()
    }
}

/** One filter: a label, an optional count, and whether it is the one applied. */
data class FilterChip(val key: String, val label: String, val count: Int? = null)

/** A row of filter chips that scrolls sideways; the applied one is filled with the accent tint. */
@Composable
fun FilterChipRow(chips: List<FilterChip>, selected: String, onSelect: (String) -> Unit, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    val state = rememberLazyListState()
    // A filter chosen off screen (a project from search, or a deep link) scrolls into view, so the row shows what's on.
    LaunchedEffect(selected) {
        val index = chips.indexOfFirst { it.key == selected }
        if (index < 0) return@LaunchedEffect
        val info = state.layoutInfo
        val seen = info.visibleItemsInfo.firstOrNull { it.index == index }
        if (seen == null || seen.offset < info.viewportStartOffset || seen.offset + seen.size > info.viewportEndOffset) {
            state.animateScrollToItem(index)
        }
    }
    LazyRow(
        modifier.fillMaxWidth(),
        state = state,
        contentPadding = PaddingValues(horizontal = MousseTokens.space4),
        horizontalArrangement = Arrangement.spacedBy(MousseTokens.space2),
    ) {
        items(chips, key = { it.key }) { chip ->
            val on = chip.key == selected
            Row(
                Modifier.heightIn(min = 34.dp)
                    .clip(MousseShapes.pill)
                    .then(if (on) Modifier.background(c.accentTint) else Modifier.border(1.dp, c.lineStrong, MousseShapes.pill))
                    .clickable(role = Role.Tab, onClick = { onSelect(chip.key) })
                    .semantics { this.selected = on }
                    .padding(horizontal = 14.dp, vertical = 7.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(chip.label, style = Mousse.type.subhead, color = if (on) c.accentText else c.textSecondary, maxLines = 1)
                chip.count?.takeIf { it > 0 }?.let {
                    Spacer(Modifier.width(6.dp))
                    Text(compactCount(it), style = Mousse.type.caption, color = if (on) c.accentText else c.textMuted)
                }
            }
        }
    }
}

fun compactCount(count: Int): String = if (count > 999) "999+" else count.toString()

/** One of desktop's six project hues. */
@Composable
fun projectHue(hue: Int): Color {
    val c = Mousse.colors
    return when (hue.mod(6)) {
        0 -> c.hue1
        1 -> c.hue2
        2 -> c.hue3
        3 -> c.hue4
        4 -> c.hue5
        else -> c.hue6
    }
}

/**
 * A project's round avatar: its monogram in its hue on a soft tint of it. With no project, a dashed ring around a
 * folder, as desktop marks threads outside any project.
 */
@Composable
fun ProjectAvatar(monogram: String, hue: Int?, size: Dp = 48.dp, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    if (hue == null || monogram.isEmpty()) {
        val ring = c.lineStrong
        Box(
            modifier.size(size).drawBehind {
                drawCircle(ring, radius = this.size.minDimension / 2 - 1.dp.toPx(),
                    style = Stroke(1.2.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(4.dp.toPx(), 3.dp.toPx()))))
            },
            contentAlignment = Alignment.Center,
        ) { Icon(MousseIcons.folder, c.textMuted, size = size * 0.42f) }
        return
    }
    val ink = projectHue(hue)
    Box(modifier.size(size).clip(CircleShape).background(ink.fade(0.16f)), contentAlignment = Alignment.Center) {
        Text(monogram, style = Mousse.type.subhead.copy(fontSize = (size.value * 0.34f).sp, fontWeight = FontWeight.SemiBold), color = ink, maxLines = 1)
    }
}

/** An unread count in the accent, or a dot when there is no number to show. */
@Composable
fun UnreadBadge(count: Int?, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    if (count == null || count <= 0) {
        Box(modifier.size(10.dp).clip(CircleShape).background(c.accent).semantics { contentDescription = "Unread" })
        return
    }
    Box(
        modifier.sizeIn(minWidth = 20.dp, minHeight = 20.dp).clip(MousseShapes.pill).background(c.accent).padding(horizontal = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(compactCount(count), style = Mousse.type.caption.copy(fontWeight = FontWeight.SemiBold), color = c.onAccent, maxLines = 1)
    }
}

/**
 * A chat-style row: a round avatar, the title in bold with the time on its right, one line under it with an optional
 * status mark, and pin and unread marks on the right. Long-press selects it; a selected row is a filled band.
 * A dimmed row is unavailable.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun ChatRow(
    title: String,
    avatar: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    time: String? = null,
    timeAccent: Boolean = false,
    line: (@Composable RowScope.() -> Unit)? = null,
    trailing: (@Composable RowScope.() -> Unit)? = null,
    label: String? = null,
    dimmed: Boolean = false,
    selected: Boolean = false,
    onClick: () -> Unit,
    onLongClick: (() -> Unit)? = null,
) {
    val c = Mousse.colors
    val haptics = LocalHapticFeedback.current
    Row(
        modifier.fillMaxWidth()
            .heightIn(min = 76.dp)
            .background(if (selected) c.accentTint else Color.Transparent)
            .combinedClickable(
                role = Role.Button,
                onClick = onClick,
                onLongClickLabel = if (onLongClick != null) "Select" else null,
                onLongClick = onLongClick?.let { long -> { haptics.performHapticFeedback(HapticFeedbackType.LongPress); long() } },
            )
            .semantics(mergeDescendants = true) {
                this.selected = selected
                if (label != null) contentDescription = label
            }
            .padding(horizontal = MousseTokens.space4, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.alpha(if (dimmed) 0.55f else 1f)) {
            avatar()
            if (selected) {
                Box(
                    Modifier.align(Alignment.BottomEnd).size(20.dp).clip(CircleShape).background(c.accent)
                        .border(2.dp, c.canvas, CircleShape),
                    contentAlignment = Alignment.Center,
                ) { Icon(MousseIcons.check, c.onAccent, size = 12.dp, weight = 2.6f) }
            }
        }
        Spacer(Modifier.width(MousseTokens.space3 + 2.dp))
        Column(Modifier.weight(1f).alpha(if (dimmed) 0.55f else 1f)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(title, style = Mousse.type.rowTitle.copy(fontWeight = FontWeight.SemiBold), color = c.text,
                    maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                if (time != null) {
                    Spacer(Modifier.width(MousseTokens.space2))
                    Text(time, style = Mousse.type.caption, color = if (timeAccent) c.accentText else c.textMuted, maxLines = 1)
                }
            }
            if (line != null || trailing != null) {
                Spacer(Modifier.height(3.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) { line?.invoke(this) }
                    if (trailing != null) {
                        Spacer(Modifier.width(MousseTokens.space2))
                        trailing()
                    }
                }
            }
        }
    }
}

/** The quiet second line of a row: muted text that ends in an ellipsis. */
@Composable
fun RowScope.RowLine(text: String, color: Color = Mousse.colors.textSecondary, modifier: Modifier = Modifier) {
    Text(text, style = Mousse.type.callout, color = color, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = modifier.weight(1f, fill = false))
}

/** WhatsApp's Archived row: a box icon, the word, and how many are in it. */
@Composable
fun ArchivedRow(count: Int, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    Row(
        modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = MousseTokens.space4, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.width(48.dp), contentAlignment = Alignment.Center) { Icon(MousseIcons.archive, c.textSecondary, size = 22.dp) }
        Spacer(Modifier.width(MousseTokens.space3 + 2.dp))
        Text("Archived", style = Mousse.type.rowTitle, color = c.text, modifier = Modifier.weight(1f))
        Text(compactCount(count), style = Mousse.type.caption, color = c.textMuted)
    }
}

/** The floating New button: the one accent-filled action on the screen, lit like the send button. */
@Composable
fun MousseFab(icon: MousseIcon, label: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    val brush = sendBrush()
    val shape = RoundedCornerShape(18.dp)
    Box(
        modifier.size(58.dp)
            .drawBehind {
                if (c.dark) drawRoundRect(c.sendGlow, Offset(-2.dp.toPx(), 2.dp.toPx()),
                    Size(size.width + 4.dp.toPx(), size.height + 4.dp.toPx()), CornerRadius(20.dp.toPx()))
            }
            .clip(shape)
            .background(brush)
            .drawBehind {
                drawRect(Brush.verticalGradient(listOf(c.sendSheen, c.sendSheenMid, Color.Transparent), endY = size.height * 0.6f))
                drawLine(c.sendEdgeTop, Offset(size.width * 0.22f, 0.75.dp.toPx()), Offset(size.width * 0.78f, 0.75.dp.toPx()), 1.dp.toPx())
            }
            .clickable(role = Role.Button, onClickLabel = label, onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) { Icon(icon, c.onAccent, size = 26.dp, weight = 2.1f) }
}

/** One bottom tab: its icon, its word, and an optional count. */
data class HomeTab(val key: String, val label: String, val icon: MousseIcon, val badge: Int = 0)

/** The bottom tabs: icon over word, the current tab's icon in a lit pill, counts as small accent badges. */
@Composable
fun BottomTabs(tabs: List<HomeTab>, selected: String, onSelect: (String) -> Unit, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    Column(modifier.fillMaxWidth().background(c.chrome)) {
        Hairline()
        Row(
            Modifier.fillMaxWidth().windowInsetsPadding(WindowInsets.navigationBars.only(WindowInsetsSides.Bottom))
                .padding(top = 8.dp, bottom = 6.dp),
            horizontalArrangement = Arrangement.SpaceEvenly,
        ) {
            for (tab in tabs) {
                val on = tab.key == selected
                Column(
                    Modifier.weight(1f).clip(MousseShapes.control)
                        .clickable(role = Role.Tab, onClick = { onSelect(tab.key) })
                        .semantics(mergeDescendants = true) {
                            this.selected = on
                            contentDescription = if (tab.badge > 0) "${tab.label}, ${tab.badge}" else tab.label
                        }
                        .padding(vertical = 2.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Box(contentAlignment = Alignment.Center) {
                        Box(
                            Modifier.size(width = 60.dp, height = 32.dp)
                                .then(if (on) Modifier.lit(MousseShapes.pill, c.accentTint, LitKind.Pill) else Modifier),
                            contentAlignment = Alignment.Center,
                        ) { Icon(tab.icon, if (on) c.accentText else c.textSecondary, size = 22.dp, weight = if (on) 2f else 1.75f) }
                        if (tab.badge > 0) {
                            Box(Modifier.align(Alignment.TopEnd).padding(end = 6.dp)) { UnreadBadge(tab.badge) }
                        }
                    }
                    Spacer(Modifier.height(4.dp))
                    Text(tab.label, style = Mousse.type.caption.copy(fontWeight = if (on) FontWeight.SemiBold else FontWeight.Normal),
                        color = if (on) c.text else c.textSecondary, maxLines = 1)
                }
            }
        }
    }
}

/**
 * The bar that replaces the title while rows or messages are selected: close, how many (or [title]), the actions as
 * icons, and the less common ones in [overflow]'s menu. System Back should clear the selection too.
 */
@Composable
fun SelectionBar(
    count: Int,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
    title: String = "$count selected",
    closeLabel: String = "Clear selection",
    overflow: List<BarAction> = emptyList(),
    actions: @Composable RowScope.() -> Unit,
) {
    val c = Mousse.colors
    Column(modifier.background(c.chrome)) {
        Row(
            Modifier.fillMaxWidth()
                .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top))
                .heightIn(min = 64.dp).padding(horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(MousseIcons.close, closeLabel, onClose, tint = c.text)
            Text(title, style = Mousse.type.headline, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).padding(start = 4.dp).semantics { liveRegion = LiveRegionMode.Polite })
            actions()
            OverflowActions(overflow)
        }
        Hairline()
    }
}

/** A thin meter for a share left (0 to 100): the accent while there is room, amber when low, red when nearly out. */
@Composable
fun ShareMeter(left: Double, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    val ink = when {
        left <= 10 -> c.danger
        left <= 25 -> c.warning
        else -> c.accent
    }
    val track = c.pressed
    Box(
        modifier.fillMaxWidth().height(6.dp).clip(MousseShapes.pill).drawBehind {
            drawRect(track)
            drawRoundRect(ink, size = Size(size.width * (left / 100.0).toFloat().coerceIn(0f, 1f), size.height), cornerRadius = CornerRadius(size.height / 2))
        },
    )
}

/** A branded empty state: the Mousse mark on a soft accent glow, a title, one line and one action. */
@Composable
fun BrandEmpty(title: String, message: String?, modifier: Modifier = Modifier, action: String? = null, onAction: () -> Unit = {}, art: (@Composable () -> Unit)? = null) {
    val c = Mousse.colors
    StateView(MousseIcons.mousse, title, message, modifier, action = action, onAction = onAction, art = {
        Box(
            Modifier.size(132.dp).drawBehind {
                drawCircle(Brush.radialGradient(listOf(c.accent.fade(if (c.dark) 0.32f else 0.22f), Color.Transparent)))
            },
            contentAlignment = Alignment.Center,
        ) { if (art != null) art() else Icon(MousseIcons.mousse, c.accentText, size = 56.dp, weight = 1.5f) }
    })
}

/** Now, ticking every [everyMs] so relative times and "Working 5m" stay right while the screen is open. */
@Composable
fun rememberNow(everyMs: Long = 30_000): Long {
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(everyMs) {
        while (true) {
            delay(everyMs)
            now = System.currentTimeMillis()
        }
    }
    return now
}

/** Desktop's ages from Unix milliseconds: "now", "5m", "3h", "2d", then a short date. */
fun ageOf(ms: Long, now: Long): String? {
    if (ms <= 0) return null
    val minutes = (now - ms) / 60_000
    return when {
        minutes < 1 -> "now"
        minutes < 60 -> "${minutes}m"
        minutes < 24 * 60 -> "${minutes / 60}h"
        minutes < 7 * 24 * 60 -> "${minutes / (24 * 60)}d"
        else -> java.text.SimpleDateFormat("d MMM", java.util.Locale.getDefault()).format(java.util.Date(ms))
    }
}

/** "just now", "5m ago", "3h ago", "2d ago", or "on 3 Dec". */
fun agoWords(ms: Long, now: Long): String {
    val age = ageOf(ms, now) ?: return "earlier"
    return when {
        age == "now" -> "just now"
        age.contains(' ') -> "on $age"
        else -> "$age ago"
    }
}

/** When something happens next, from now: "in 40m", "in 3h", "Mon 09:00". */
fun untilWords(ms: Long, now: Long): String {
    val minutes = (ms - now) / 60_000
    return when {
        minutes < 1 -> "now"
        minutes < 60 -> "in ${minutes}m"
        minutes < 24 * 60 -> "in ${minutes / 60}h" + (minutes % 60).let { if (it >= 5 && minutes < 6 * 60) " ${it}m" else "" }
        else -> java.text.SimpleDateFormat("EEE HH:mm", java.util.Locale.getDefault()).format(java.util.Date(ms))
    }
}

/** A duration as desktop words it on a working row: "now", "5m", "1h 20m". */
fun spanOf(fromMs: Long, now: Long): String {
    val minutes = ((now - fromMs) / 60_000).coerceAtLeast(0)
    return when {
        minutes < 1 -> "now"
        minutes < 60 -> "${minutes}m"
        minutes % 60 == 0L -> "${minutes / 60}h"
        else -> "${minutes / 60}h ${minutes % 60}m"
    }
}
