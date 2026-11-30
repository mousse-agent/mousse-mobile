package work.mousse.mobile

import android.content.res.Configuration
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.fadeIn
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LargeTopAppBar
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.TopAppBarScrollBehavior
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** A line icon from design/mobile-icons.json: ops on a 24-unit grid (see the generator). */
internal class MousseIcon(
    val name: String,
    val stroke: FloatArray? = null,
    val fill: FloatArray? = null,
    val circles: FloatArray? = null,
    val fillCircles: FloatArray? = null,
    val rects: FloatArray? = null,
    val fillRects: FloatArray? = null,
) {
    val strokePath: Path? by lazy { stroke?.let(::opsPath) }
    val fillPath: Path? by lazy { fill?.let(::opsPath) }
}

private fun opsPath(ops: FloatArray): Path = Path().apply {
    var i = 0
    while (i < ops.size) {
        when (ops[i].toInt()) {
            0 -> { moveTo(ops[i + 1], ops[i + 2]); i += 3 }
            1 -> { lineTo(ops[i + 1], ops[i + 2]); i += 3 }
            2 -> { cubicTo(ops[i + 1], ops[i + 2], ops[i + 3], ops[i + 4], ops[i + 5], ops[i + 6]); i += 7 }
            else -> { close(); i += 1 }
        }
    }
}

@Composable
internal fun Icon(icon: MousseIcon, tint: Color, modifier: Modifier = Modifier, size: Dp = 20.dp, weight: Float = 1.75f) {
    Canvas(modifier.size(size)) {
        val unit = this.size.minDimension / 24f
        val line = Stroke(width = weight * unit, cap = StrokeCap.Round, join = StrokeJoin.Round)
        scale(unit, unit, pivot = Offset.Zero) {
            icon.strokePath?.let { drawPath(it, tint, style = Stroke(weight, cap = StrokeCap.Round, join = StrokeJoin.Round)) }
            icon.fillPath?.let { drawPath(it, tint) }
        }
        icon.circles?.let { c ->
            for (i in c.indices step 3) drawCircle(tint, c[i + 2] * unit, Offset(c[i] * unit, c[i + 1] * unit), style = line)
        }
        icon.fillCircles?.let { c ->
            for (i in c.indices step 3) drawCircle(tint, c[i + 2] * unit, Offset(c[i] * unit, c[i + 1] * unit))
        }
        icon.rects?.let { r ->
            for (i in r.indices step 5) drawRoundRect(tint, Offset(r[i] * unit, r[i + 1] * unit),
                Size(r[i + 2] * unit, r[i + 3] * unit), CornerRadius(r[i + 4] * unit), style = line)
        }
        icon.fillRects?.let { r ->
            for (i in r.indices step 5) drawRoundRect(tint, Offset(r[i] * unit, r[i + 1] * unit),
                Size(r[i + 2] * unit, r[i + 3] * unit), CornerRadius(r[i + 4] * unit))
        }
    }
}

/** An icon-only button: a 48dp touch target, a 40dp lit circle when pressed, and a spoken label. */
@Composable
internal fun IconButton(
    icon: MousseIcon,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    tint: Color = Mousse.colors.textSecondary,
    iconSize: Dp = 22.dp,
) {
    Box(
        modifier.size(MousseTokens.touch)
            .clip(CircleShape)
            .clickable(
                enabled = enabled, role = Role.Button, onClickLabel = label,
                interactionSource = remember { MutableInteractionSource() },
                indication = ripple(bounded = true, radius = MousseTokens.iconButton / 2),
                onClick = onClick,
            )
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, if (enabled) tint else tint.fade(0.4f), size = iconSize)
    }
}

internal enum class ButtonKind { Primary, Neutral, Quiet, Danger }

/** Desktop's buttons: neutral fills by default, one accent-tinted primary at most. */
@Composable
internal fun MousseButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    kind: ButtonKind = ButtonKind.Neutral,
    enabled: Boolean = true,
    icon: MousseIcon? = null,
) {
    val c = Mousse.colors
    val (fill, border, ink) = when (kind) {
        ButtonKind.Primary -> Triple(c.accentTint, c.accent.fade(0.55f), c.accentText)
        ButtonKind.Neutral -> Triple(c.pressed, Color.Transparent, c.text)
        ButtonKind.Quiet -> Triple(Color.Transparent, Color.Transparent, c.textSecondary)
        ButtonKind.Danger -> Triple(c.danger.fade(0.12f), Color.Transparent, c.danger)
    }
    // The surface is drawn in its own layer so a translucent fill and edge show the same whether or not the label is dimmed.
    Box(
        modifier.heightIn(min = MousseTokens.touch)
            .graphicsLayer(shape = MousseShapes.control, clip = true)
            .drawBehind {
                val radius = CornerRadius(MousseTokens.radiusControl.toPx())
                drawRoundRect(fill, cornerRadius = radius)
                if (border.alpha > 0f) {
                    val inset = 0.5.dp.toPx()
                    drawRoundRect(border, Offset(inset, inset), Size(size.width - 2 * inset, size.height - 2 * inset),
                        CornerRadius(radius.x - inset), style = Stroke(1.dp.toPx()))
                }
            }
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            Modifier.alpha(if (enabled) 1f else 0.45f).padding(horizontal = MousseTokens.space4),
            horizontalArrangement = Arrangement.Center,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (icon != null) {
                Icon(icon, ink, size = 18.dp)
                Spacer(Modifier.width(MousseTokens.space2))
            }
            Text(text, style = Mousse.type.subhead, color = ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** A soft-filled field with a hairline, used for every text entry outside the composer. */
@Composable
internal fun MousseTextField(
    value: String,
    onValueChange: (String) -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    placeholder: String? = null,
    enabled: Boolean = true,
    singleLine: Boolean = true,
    style: TextStyle = Mousse.type.body,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
    keyboardActions: KeyboardActions = KeyboardActions.Default,
    visualTransformation: VisualTransformation = VisualTransformation.None,
) {
    val c = Mousse.colors
    Column(modifier) {
        Text(label, style = Mousse.type.caption, color = c.textSecondary,
            modifier = Modifier.padding(start = 4.dp, bottom = 6.dp))
        BasicTextField(
            value = value,
            onValueChange = onValueChange,
            enabled = enabled,
            singleLine = singleLine,
            textStyle = style.copy(color = c.text),
            cursorBrush = SolidColor(c.accent),
            keyboardOptions = keyboardOptions,
            keyboardActions = keyboardActions,
            visualTransformation = visualTransformation,
            modifier = Modifier.fillMaxWidth().semantics { contentDescription = label },
            decorationBox = { inner ->
                Box(
                    Modifier.fillMaxWidth().heightIn(min = MousseTokens.touch)
                        .clip(MousseShapes.control)
                        .background(c.raised)
                        .border(1.dp, c.lineStrong, MousseShapes.control)
                        .padding(horizontal = 14.dp, vertical = 12.dp),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    if (value.isEmpty() && placeholder != null) {
                        Text(placeholder, style = style, color = c.placeholder, maxLines = 1)
                    }
                    inner()
                }
            },
        )
    }
}

internal enum class Tone { Neutral, Running, Success, Warning, Danger, NeedsYou, Accent }

@Composable
internal fun Tone.color(): Color = when (this) {
    Tone.Neutral -> Mousse.colors.textSecondary
    Tone.Running -> Mousse.colors.running
    Tone.Success -> Mousse.colors.success
    Tone.Warning -> Mousse.colors.warning
    Tone.Danger -> Mousse.colors.danger
    Tone.NeedsYou -> Mousse.colors.needsYou
    Tone.Accent -> Mousse.colors.accentText
}

/** A small status chip: a dot and a word, tinted by its tone. */
@Composable
internal fun StatusChip(text: String, tone: Tone, modifier: Modifier = Modifier) {
    val ink = tone.color()
    Row(
        modifier.clip(MousseShapes.pill).background(ink.fade(0.12f))
            .padding(start = 7.dp, end = 9.dp, top = 3.dp, bottom = 3.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(6.dp).clip(CircleShape).background(ink))
        Spacer(Modifier.width(5.dp))
        Text(text, style = Mousse.type.caption, color = ink, maxLines = 1)
    }
}

/** One lit surface for a group of rows, with hairlines between them (never nested). */
@Composable
internal fun GroupCard(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(modifier.fillMaxWidth().lit(MousseShapes.card).clip(MousseShapes.card), content = content)
}

@Composable
internal fun Hairline(modifier: Modifier = Modifier, inset: Dp = 0.dp) {
    Box(modifier.padding(start = inset).fillMaxWidth().height(1.dp).background(Mousse.colors.line))
}

@Composable
internal fun SectionLabel(text: String, modifier: Modifier = Modifier) {
    Text(text, style = Mousse.type.caption, color = Mousse.colors.textSecondary,
        modifier = modifier.padding(start = MousseTokens.space4 + 4.dp, end = MousseTokens.space4, top = MousseTokens.space4, bottom = 6.dp)
            .semantics { heading() })
}

/** Empty, offline and error states: an icon in a soft tile, a title, one line, and at most one action. */
@Composable
internal fun StateView(
    icon: MousseIcon,
    title: String,
    message: String? = null,
    modifier: Modifier = Modifier,
    tone: Tone = Tone.Neutral,
    action: String? = null,
    onAction: () -> Unit = {},
    art: (@Composable () -> Unit)? = null,
) {
    val c = Mousse.colors
    Column(
        modifier.fillMaxWidth().padding(horizontal = MousseTokens.space5, vertical = MousseTokens.space6),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        if (art != null) art() else Box(
            Modifier.size(52.dp).clip(RoundedCornerShapeOf(16.dp)).background(tone.color().fade(0.12f)),
            contentAlignment = Alignment.Center,
        ) { Icon(icon, tone.color(), size = 24.dp) }
        Spacer(Modifier.height(MousseTokens.space4))
        Text(title, style = Mousse.type.headline, color = c.text, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        if (message != null) {
            Spacer(Modifier.height(6.dp))
            Text(message, style = Mousse.type.callout, color = c.textSecondary,
                textAlign = androidx.compose.ui.text.style.TextAlign.Center, modifier = Modifier.widthIn(max = 320.dp))
        }
        if (action != null) {
            Spacer(Modifier.height(MousseTokens.space4))
            MousseButton(action, onAction)
        }
    }
}

private fun RoundedCornerShapeOf(radius: Dp) = androidx.compose.foundation.shape.RoundedCornerShape(radius)

/** Placeholder rows while a list loads; still when motion is reduced. */
@Composable
internal fun SkeletonRows(count: Int = 6, modifier: Modifier = Modifier, leading: Boolean = true) {
    val pulse = if (Mousse.reduceMotion) 1f else {
        val motion = rememberInfiniteTransition(label = "Skeleton")
        val value by motion.animateFloat(0.55f, 1f, infiniteRepeatable(tween(900), RepeatMode.Reverse), label = "Skeleton pulse")
        value
    }
    val shade = Mousse.colors.skeleton
    Column(modifier.fillMaxWidth().alpha(pulse).semantics { contentDescription = "Loading" }) {
        repeat(count) { index ->
            Row(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4, vertical = 14.dp),
                verticalAlignment = Alignment.CenterVertically) {
                if (leading) {
                    Box(Modifier.size(36.dp).clip(RoundedCornerShapeOf(10.dp)).background(shade))
                    Spacer(Modifier.width(MousseTokens.space3))
                }
                Column(Modifier.weight(1f)) {
                    Box(Modifier.fillMaxWidth(if (index % 2 == 0) 0.38f else 0.3f).height(10.dp).clip(MousseShapes.pill).background(shade))
                    Spacer(Modifier.height(9.dp))
                    Box(Modifier.fillMaxWidth(if (index % 3 == 0) 0.82f else 0.66f).height(13.dp).clip(MousseShapes.pill).background(shade))
                }
            }
        }
    }
}

/** A small accent spinner, or a still ring when motion is reduced. */
@Composable
internal fun Spinner(size: Dp = 14.dp, color: Color = Mousse.colors.running, modifier: Modifier = Modifier) {
    val angle = if (Mousse.reduceMotion) 0f else {
        val motion = rememberInfiniteTransition(label = "Spinner")
        val value by motion.animateFloat(0f, 360f, infiniteRepeatable(tween(900, easing = LinearEasing)), label = "Spinner turn")
        value
    }
    Canvas(modifier.size(size).rotate(angle)) {
        val w = this.size.minDimension * 0.14f
        drawArc(color.fade(0.22f), 0f, 360f, false, style = Stroke(w), topLeft = Offset(w / 2, w / 2),
            size = Size(this.size.width - w, this.size.height - w))
        drawArc(color, -90f, 110f, false, style = Stroke(w, cap = StrokeCap.Round), topLeft = Offset(w / 2, w / 2),
            size = Size(this.size.width - w, this.size.height - w))
    }
}

/** Desktop's live-step dots: three 4dp dots on a 1.2s cycle, still when motion is reduced. */
@Composable
internal fun WorkingDots(color: Color = Mousse.colors.accent, modifier: Modifier = Modifier) {
    val phase = if (Mousse.reduceMotion) -1f else {
        val motion = rememberInfiniteTransition(label = "Working")
        val value by motion.animateFloat(0f, 3f, infiniteRepeatable(tween(1200, easing = LinearEasing)), label = "Working dots")
        value
    }
    Row(modifier.height(18.dp), horizontalArrangement = Arrangement.spacedBy(3.dp), verticalAlignment = Alignment.CenterVertically) {
        repeat(3) { index ->
            val lit = phase < 0 || phase.toInt() == index
            Box(Modifier.size(5.dp).clip(CircleShape).background(color.fade(if (lit) 1f else 0.35f)))
        }
    }
}

/** The top bar for list screens: a large title that collapses as the list scrolls (Material's native behaviour). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun LargeTitleBar(
    title: String,
    scroll: TopAppBarScrollBehavior,
    onBack: (() -> Unit)? = null,
    actions: @Composable RowScope.() -> Unit = {},
) {
    val c = Mousse.colors
    LargeTopAppBar(
        title = { Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.semantics { heading() }) },
        navigationIcon = { if (onBack != null) IconButton(MousseIcons.back, "Back", onBack, tint = c.text) },
        actions = actions,
        scrollBehavior = scroll,
        windowInsets = WindowInsets.safeDrawing.only(WindowInsetsSides.Top),
        colors = TopAppBarDefaults.largeTopAppBarColors(
            containerColor = c.canvas, scrolledContainerColor = c.chrome,
            titleContentColor = c.text, navigationIconContentColor = c.text, actionIconContentColor = c.textSecondary,
        ),
    )
}

/** The top bar for detail screens: back, a title with an optional subtitle line, and actions. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun DetailBar(
    title: String,
    onBack: () -> Unit,
    subtitle: (@Composable () -> Unit)? = null,
    leading: (@Composable () -> Unit)? = null,
    onTitleClick: (() -> Unit)? = null,
    titleClickLabel: String? = null,
    actions: @Composable RowScope.() -> Unit = {},
) {
    val c = Mousse.colors
    if (typingInLandscape()) {
        // Typing in landscape: the bar gives its height to the conversation; system Back still leaves.
        Box(Modifier.fillMaxWidth().background(c.chrome).windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top)))
        return
    }
    Column {
        TopAppBar(
            title = {
                // With [onTitleClick] the face, name and status line are one big target, as WhatsApp's chat header.
                Row(
                    if (onTitleClick == null) Modifier else Modifier.heightIn(min = MousseTokens.touch).clip(MousseShapes.control)
                        .clickable(role = Role.Button, onClickLabel = titleClickLabel, onClick = onTitleClick).padding(end = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (leading != null) {
                        leading()
                        Spacer(Modifier.width(10.dp))
                    }
                    Column {
                        Text(title, style = Mousse.type.headline, color = c.text, maxLines = 1,
                            overflow = TextOverflow.Ellipsis, modifier = Modifier.semantics { heading() })
                        if (subtitle != null) subtitle()
                    }
                }
            },
            navigationIcon = { IconButton(MousseIcons.back, "Back", onBack, tint = c.text) },
            actions = actions,
            windowInsets = WindowInsets.safeDrawing.only(WindowInsetsSides.Top),
            colors = TopAppBarDefaults.topAppBarColors(containerColor = c.chrome, titleContentColor = c.text),
        )
        Hairline()
    }
}

/** A list row: leading art, a title with a detail line, and trailing content; at least 56dp tall. */
@Composable
internal fun ListRow(
    title: String,
    modifier: Modifier = Modifier,
    detail: (@Composable () -> Unit)? = null,
    leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable RowScope.() -> Unit)? = null,
    onClick: (() -> Unit)? = null,
    titleStyle: TextStyle = Mousse.type.rowTitle,
    titleColor: Color = Mousse.colors.text,
    padding: PaddingValues = PaddingValues(horizontal = MousseTokens.space4, vertical = 12.dp),
) {
    Row(
        modifier.fillMaxWidth()
            .heightIn(min = 64.dp)
            .then(if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier)
            .padding(padding),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (leading != null) {
            leading()
            Spacer(Modifier.width(MousseTokens.space3))
        }
        Column(Modifier.weight(1f)) {
            Text(title, style = titleStyle, color = titleColor, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (detail != null) {
                Spacer(Modifier.height(3.dp))
                detail()
            }
        }
        if (trailing != null) {
            Spacer(Modifier.width(MousseTokens.space2))
            trailing()
        }
    }
}

/** A soft tile holding an icon, used as a row's leading art. */
@Composable
internal fun IconTile(icon: MousseIcon, tint: Color = Mousse.colors.accentText, size: Dp = 36.dp) {
    Box(
        Modifier.size(size).clip(RoundedCornerShapeOf(10.dp)).background(tint.fade(0.13f)),
        contentAlignment = Alignment.Center,
    ) { Icon(icon, tint, size = size * 0.55f) }
}

@Composable
internal fun Chevron() {
    Icon(MousseIcons.chevronRight, Mousse.colors.textMuted.fade(0.7f), size = 18.dp)
}

/** The screen background with edge-to-edge content; children decide their own insets. */
@Composable
internal fun Screen(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(
        modifier.fillMaxSize().background(Mousse.colors.canvas)
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)),
        content = content,
    )
}

/** A gradient send button fill, as desktop's --gradient-accent. */
@Composable
internal fun sendBrush(): Brush = Brush.linearGradient(listOf(Mousse.colors.sendStart, Mousse.colors.sendEnd))

internal fun Modifier.minTouch(): Modifier = this.sizeIn(minWidth = MousseTokens.touch, minHeight = MousseTokens.touch)

/** Where sheets draw: above every screen, in the app's own window, so they move with the keyboard like the composer. */
internal class SheetHost {
    internal var shown by mutableStateOf<Pair<Any, @Composable () -> Unit>?>(null)
}

internal val LocalSheetHost = staticCompositionLocalOf { SheetHost() }

/** Draws the open sheet, if any; placed last in the app's root so it covers the screens. */
@Composable
internal fun SheetLayer(host: SheetHost) {
    host.shown?.second?.invoke()
}

/**
 * A bottom sheet on desktop's elevated surface: a short handle, a title, an optional line under it, then the content.
 * Tapping outside or Back closes it.
 */
@Composable
internal fun MousseSheet(
    title: String,
    onDismiss: () -> Unit,
    subtitle: String? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val host = LocalSheetHost.current
    val token = remember { Any() }
    val sheet: @Composable () -> Unit = { SheetSurface(title, onDismiss, subtitle, content) }
    SideEffect { host.shown = token to sheet }
    DisposableEffect(host) {
        onDispose { if (host.shown?.first === token) host.shown = null }
    }
}

@Composable
private fun SheetSurface(title: String, onDismiss: () -> Unit, subtitle: String?, content: @Composable ColumnScope.() -> Unit) {
    val c = Mousse.colors
    BackHandler(onBack = onDismiss)
    val outside = remember { MutableInteractionSource() }
    val entering = remember { MutableTransitionState(false).apply { targetState = true } }
    val reduceMotion = Mousse.reduceMotion
    Box(
        Modifier.fillMaxSize().background(c.scrim)
            .clickable(interactionSource = outside, indication = null, onClickLabel = "Close", onClick = onDismiss)
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal)),
        contentAlignment = Alignment.BottomCenter,
    ) {
        AnimatedVisibility(entering, enter = if (reduceMotion) fadeIn(tween(0)) else slideInVertically(tween(220)) { it / 3 } + fadeIn(tween(160))) {
            Column(
                Modifier.widthIn(max = 640.dp).fillMaxWidth()
                    .lit(RoundedCornerShape(topStart = MousseTokens.radiusSheet, topEnd = MousseTokens.radiusSheet), c.elevated, LitKind.Sheet)
                    .clip(RoundedCornerShape(topStart = MousseTokens.radiusSheet, topEnd = MousseTokens.radiusSheet))
                    .pointerInput(Unit) { detectTapGestures { } } // taps on the sheet stay on it
                    .windowInsetsPadding(WindowInsets.ime.union(WindowInsets.navigationBars).only(WindowInsetsSides.Bottom))
                    .padding(bottom = MousseTokens.space4),
            ) {
                Box(Modifier.align(Alignment.CenterHorizontally).padding(top = 10.dp, bottom = 10.dp)
                    .size(width = 36.dp, height = 4.dp).clip(MousseShapes.pill).background(c.lineStrong))
                Text(title, style = Mousse.type.headline, color = c.text,
                    modifier = Modifier.padding(horizontal = MousseTokens.space5).semantics { heading() })
                if (subtitle != null) {
                    Text(subtitle, style = Mousse.type.footnote, color = c.textSecondary,
                        modifier = Modifier.padding(start = MousseTokens.space5, end = MousseTokens.space5, top = 2.dp))
                }
                Spacer(Modifier.height(MousseTokens.space3))
                content()
            }
        }
    }
}

/** One choice in a sheet: its name, an optional line under it, and a check when it is the current one. */
@Composable
internal fun ChoiceRow(
    title: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    detail: String? = null,
    selected: Boolean = false,
    enabled: Boolean = true,
    icon: MousseIcon? = null,
) {
    val c = Mousse.colors
    Row(
        modifier.fillMaxWidth()
            .padding(horizontal = MousseTokens.space2)
            .heightIn(min = MousseTokens.touch)
            .then(if (selected) Modifier.selectedBand(MousseShapes.control) else Modifier)
            .clip(MousseShapes.control)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .semantics { this.selected = selected }
            .alpha(if (enabled) 1f else 0.45f)
            .padding(horizontal = MousseTokens.space3, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Icon(icon, c.textSecondary, size = 19.dp)
            Spacer(Modifier.width(MousseTokens.space3))
        }
        Column(Modifier.weight(1f)) {
            Text(title, style = Mousse.type.body, color = c.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (detail != null) Text(detail, style = Mousse.type.footnote, color = c.textSecondary)
        }
        if (selected) {
            Spacer(Modifier.width(MousseTokens.space2))
            Icon(MousseIcons.check, c.accentText, size = 18.dp)
        }
    }
}

/** A soft-filled, borderless search field with a leading icon. */
@Composable
internal fun SearchField(value: String, onValueChange: (String) -> Unit, label: String, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    BasicTextField(
        value = value,
        onValueChange = onValueChange,
        singleLine = true,
        textStyle = Mousse.type.body.copy(color = c.text),
        cursorBrush = SolidColor(c.accent),
        modifier = modifier.fillMaxWidth().semantics { contentDescription = label },
        decorationBox = { inner ->
            Row(
                Modifier.fillMaxWidth().heightIn(min = 44.dp).clip(MousseShapes.control).background(c.pressed)
                    .padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(MousseIcons.search, c.textMuted, size = 17.dp)
                Spacer(Modifier.width(MousseTokens.space2))
                Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                    if (value.isEmpty()) Text(label, style = Mousse.type.body, color = c.placeholder, maxLines = 1)
                    inner()
                }
                if (value.isNotEmpty()) IconButton(MousseIcons.close, "Clear", { onValueChange("") }, iconSize = 16.dp)
            }
        },
    )
}

/** A quiet line inside a sheet: a note, an empty result, or a refusal. */
@Composable
internal fun SheetNote(text: String, modifier: Modifier = Modifier, tone: Tone = Tone.Neutral) {
    Text(text, style = Mousse.type.callout, color = tone.color(),
        modifier = modifier.fillMaxWidth().padding(horizontal = MousseTokens.space5, vertical = MousseTokens.space3))
}

/** True while the keyboard is up in landscape, where only a strip of the screen stays above it. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun typingInLandscape(): Boolean =
    WindowInsets.isImeVisible && LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE

/** Dims a colour by [factor] of its own alpha, so translucent tokens get lighter instead of being reset. */
internal fun Color.fade(factor: Float): Color = copy(alpha = alpha * factor)
