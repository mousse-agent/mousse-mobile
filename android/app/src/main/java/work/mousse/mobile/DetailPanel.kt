package work.mousse.mobile

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.MutatePriority
import androidx.compose.foundation.MutatorMutex
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitHorizontalTouchSlopOrCancellation
import androidx.compose.foundation.gestures.horizontalDrag
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/**
 * A detail panel that slides in from the right over a screen (docs/phone-bot-panel.md): a bot's panel now, a
 * thread's info next. The screen and the panel behave as two pages side by side: a swipe to the left that starts
 * anywhere on the screen's swipe area drags the panel in under the finger, and a swipe to the right on the panel, its
 * back button or system Back closes it. Anything that scrolls sideways (code blocks, tables, chips) and any up-or-down
 * scroll keep their touches: the swipe starts only when nothing under the finger claimed it. It never starts at an
 * edge on purpose: with gesture navigation both edges are system Back.
 */
@Stable
internal class DetailPanelState(open: Boolean = false) {
    /** 0 closed, 1 open; it follows the finger while a swipe moves it. */
    var progress by mutableFloatStateOf(if (open) 1f else 0f)
        private set
    val visible by derivedStateOf { progress > 0f }
    val open by derivedStateOf { progress >= 1f }
    private val motion = MutatorMutex()

    suspend fun open(animated: Boolean = true) = settle(1f, 0f, animated)
    suspend fun close(animated: Boolean = true) = settle(0f, 0f, animated)

    internal suspend fun settle(target: Float, velocity: Float, animated: Boolean) = motion.mutate {
        if (!animated) {
            progress = target
            return@mutate
        }
        animate(progress, target, velocity, spring(dampingRatio = 1f, stiffness = Spring.StiffnessMediumLow)) { value, _ ->
            progress = value.coerceIn(0f, 1f)
        }
    }

    /** A swipe took over: any settling stops where it is. */
    internal suspend fun hold() = motion.mutate(MutatePriority.UserInput) {}

    internal fun dragBy(delta: Float) {
        progress = (progress + delta).coerceIn(0f, 1f)
    }
}

@Composable
internal fun rememberDetailPanelState(open: Boolean = false) = remember { DetailPanelState(open) }

/**
 * Where a let-go swipe settles: a flick decides (faster than 1.2 panel widths a second), else the nearer side.
 * `speed` is in panel widths a second, positive toward open.
 */
internal fun detailPanelTarget(progress: Float, speed: Float): Float = when {
    speed > 1.2f -> 1f
    speed < -1.2f -> 0f
    progress >= 0.5f -> 1f
    else -> 0f
}

/**
 * The swipe that moves a detail panel. On the screen (`opens`) only a swipe to the left starts it; on the panel only a
 * swipe to the right. It starts once the finger moved sideways past the touch slop, mostly sideways, and nothing under
 * it (a sideways scroll, the list's own scroll, text selection) consumed the touch first.
 */
internal fun Modifier.detailPanelSwipe(
    state: DetailPanelState,
    scope: CoroutineScope,
    opens: Boolean,
    animated: Boolean = true,
    enabled: Boolean = true,
): Modifier = if (!enabled) this else pointerInput(state, opens, animated) {
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false)
        val tracker = VelocityTracker()
        tracker.addPosition(down.uptimeMillis, down.position)
        val start = awaitHorizontalTouchSlopOrCancellation(down.id) { change, over ->
            val moved = change.position - down.position
            val way = if (opens) over < 0 else over > 0
            if (way && abs(moved.x) > abs(moved.y) * 1.5f) change.consume()
        } ?: return@awaitEachGesture
        scope.launch { state.hold() }
        val width = size.width.toFloat().coerceAtLeast(1f)
        state.dragBy(-(start.position.x - down.position.x) / width)
        tracker.addPosition(start.uptimeMillis, start.position)
        horizontalDrag(start.id) { change ->
            state.dragBy(-change.positionChange().x / width)
            tracker.addPosition(change.uptimeMillis, change.position)
            change.consume()
        }
        val speed = -tracker.calculateVelocity().x / width
        val target = detailPanelTarget(state.progress, speed)
        scope.launch { state.settle(target, speed, animated) }
    }
}

/**
 * Draws [content] with [panel] over it at the panel's progress. The content moves a little to the left and dims as the
 * panel comes in, as a pushed page does; once the panel is fully open the content leaves the accessibility tree.
 */
@Composable
internal fun DetailPanelHost(
    state: DetailPanelState,
    modifier: Modifier = Modifier,
    panel: @Composable BoxScope.() -> Unit,
    content: @Composable BoxScope.() -> Unit,
) {
    val scope = rememberCoroutineScope()
    val animated = !Mousse.reduceMotion
    BackHandler(state.visible) { scope.launch { state.close(animated) } }
    Box(modifier.fillMaxSize()) {
        Box(
            Modifier.fillMaxSize()
                .graphicsLayer { translationX = -0.25f * size.width * state.progress }
                .then(if (state.open) Modifier.clearAndSetSemantics { } else Modifier),
            content = content,
        )
        if (state.visible) {
            Box(
                Modifier.fillMaxSize()
                    .graphicsLayer { alpha = state.progress }
                    .background(Color.Black.copy(alpha = 0.32f))
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() }, indication = null,
                        onClickLabel = "Close", onClick = { scope.launch { state.close(animated) } },
                    ),
            )
            Box(
                Modifier.fillMaxSize()
                    .graphicsLayer { translationX = (1f - state.progress) * size.width }
                    .background(Mousse.colors.canvas)
                    .detailPanelSwipe(state, scope, opens = false, animated = animated),
                content = panel,
            )
        }
    }
}

/** A section switcher under a panel's bar: text tabs, each a full 48dp target, scrolling sideways when they don't fit. */
@Composable
internal fun SectionTabs(sections: List<String>, selected: Int, onSelect: (Int) -> Unit, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    Row(
        modifier.fillMaxWidth().horizontalScroll(rememberScrollState())
            .padding(horizontal = MousseTokens.space2),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        sections.forEachIndexed { index, title ->
            val chosen = index == selected
            Box(
                Modifier.heightIn(min = MousseTokens.touch)
                    .clip(MousseShapes.pill)
                    .clickable(role = Role.Tab, onClick = { onSelect(index) })
                    .semantics { this.selected = chosen }
                    .padding(horizontal = 2.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    title, style = Mousse.type.subhead, color = if (chosen) c.text else c.textSecondary, maxLines = 1,
                    modifier = Modifier.clip(MousseShapes.pill)
                        .then(if (chosen) Modifier.selectedBand(MousseShapes.pill).background(c.pressed) else Modifier)
                        .padding(horizontal = 12.dp, vertical = 8.dp),
                )
            }
        }
    }
}

/**
 * A share of something: its name, "62% left", a bar, and a quiet line under it (when it resets). A share left warns as
 * it falls; a share used ([rising]) warns as it climbs.
 */
@Composable
internal fun UsageBar(
    label: String,
    left: Int,
    modifier: Modifier = Modifier,
    detail: String? = null,
    leftLabel: String = "left",
    rising: Boolean = false,
) {
    val c = Mousse.colors
    val share = left.coerceIn(0, 100)
    val low = if (rising) 100 - share else share
    val ink = when {
        low <= 10 -> c.danger
        low <= 30 -> c.warning
        else -> c.accent
    }
    Column(
        modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4, vertical = 12.dp)
            .semantics(mergeDescendants = true) { contentDescription = "$label, $share% $leftLabel" + (detail?.let { ", $it" } ?: "") },
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(label, style = Mousse.type.rowTitle, color = c.text, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text("$share% $leftLabel", style = Mousse.type.footnote, color = c.textSecondary)
        }
        Spacer(Modifier.height(8.dp))
        Box(Modifier.fillMaxWidth().height(6.dp).clip(MousseShapes.pill).background(c.sunken)) {
            Box(Modifier.fillMaxWidth(share / 100f).height(6.dp).clip(MousseShapes.pill).background(ink))
        }
        if (detail != null) {
            Spacer(Modifier.height(6.dp))
            Text(detail, style = Mousse.type.caption, color = c.textMuted)
        }
    }
}

/**
 * A row in a tree (a thread and its children): indented by its depth, the indent stops growing after four levels; an
 * open-close button when it may have children, and the row itself opens it. Every target is at least 48dp.
 */
@Composable
internal fun TreeRow(
    title: String,
    depth: Int,
    modifier: Modifier = Modifier,
    detail: (@Composable () -> Unit)? = null,
    dot: Color? = null,
    expanded: Boolean? = null,
    onExpand: (() -> Unit)? = null,
    onClick: (() -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
) {
    val c = Mousse.colors
    val indent: Dp = 16.dp * depth.coerceIn(0, 4)
    Row(
        modifier.fillMaxWidth().heightIn(min = 56.dp)
            .then(if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier)
            .padding(start = 4.dp + indent, end = MousseTokens.space2),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (expanded != null && onExpand != null) {
            IconButton(
                if (expanded) MousseIcons.chevronDown else MousseIcons.chevronRight,
                if (expanded) "Hide what $title started" else "Show what $title started",
                onExpand, iconSize = 18.dp,
            )
        } else {
            Spacer(Modifier.width(MousseTokens.space3))
        }
        if (dot != null) {
            Box(Modifier.size(8.dp).clip(CircleShape).background(dot))
            Spacer(Modifier.width(10.dp))
        }
        Column(Modifier.weight(1f).padding(vertical = 10.dp)) {
            Text(title, style = Mousse.type.rowTitle, color = c.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (detail != null) {
                Spacer(Modifier.height(2.dp))
                detail()
            }
        }
        if (trailing != null) trailing()
    }
}
