package work.mousse.mobile

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/**
 * Desktop's composer on a phone, laid out as WhatsApp's: one raised, rounded field that grows only with the text (up to
 * [maxLines]), and the round [action] (send, stop or done) outside it on the right, as its own circle. [top] sits above
 * the text (attachments waiting to go, a quoted reply), [leading] before it (emoji), [trailing] after it (attach, the
 * microphone, a steer pill) and [bottom] under it (the listening bar while dictating). Focusing it runs desktop's rim
 * glint once.
 */
@Composable
fun MessageComposer(
    value: TextFieldValue,
    onValueChange: (TextFieldValue) -> Unit,
    action: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    placeholder: String = "Message",
    focusRequester: FocusRequester = remember { FocusRequester() },
    maxLines: Int = 6,
    textModifier: Modifier = Modifier,
    top: (@Composable ColumnScope.() -> Unit)? = null,
    leading: (@Composable RowScope.() -> Unit)? = null,
    trailing: @Composable RowScope.() -> Unit = {},
    bottom: (@Composable ColumnScope.() -> Unit)? = null,
) {
    val c = Mousse.colors
    val scope = rememberCoroutineScope()
    // Focusing it runs the rim glint once from 30% to the middle, then it rests there.
    val glint = remember { Animatable(0.5f) }
    val still = Mousse.still
    Row(modifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom) {
        Column(
            Modifier.weight(1f)
                .lit(MousseShapes.composer, c.raised, LitKind.Composer, glint.asState())
                .clip(MousseShapes.composer)
                .onFocusChanged { focus ->
                    if (focus.hasFocus && !still) scope.launch {
                        glint.snapTo(0.3f)
                        glint.animateTo(0.5f, tween(640, easing = FastOutSlowInEasing))
                    }
                },
        ) {
            top?.invoke(this)
            // One line is the circle's height: the icons' 48dp targets sit in the rounded ends, the text between them.
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom) {
                if (leading != null) leading() else Spacer(Modifier.width(MousseTokens.space4))
                BasicTextField(
                    value = value,
                    onValueChange = onValueChange,
                    enabled = enabled,
                    textStyle = Mousse.type.body.copy(color = c.text),
                    cursorBrush = SolidColor(c.accent),
                    maxLines = maxLines,
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                    modifier = Modifier.weight(1f).heightIn(min = MousseTokens.touch).focusRequester(focusRequester)
                        .then(textModifier)
                        .semantics { contentDescription = placeholder },
                    decorationBox = { inner ->
                        Box(Modifier.padding(vertical = 12.dp), contentAlignment = Alignment.CenterStart) {
                            if (value.text.isEmpty()) Text(placeholder, style = Mousse.type.body, color = c.placeholder, maxLines = 1)
                            inner()
                        }
                    },
                )
                trailing()
            }
            bottom?.invoke(this)
        }
        Spacer(Modifier.width(MousseTokens.composerGap))
        action()
    }
}

/** How long a composer tool takes to step aside for the text, or to come back. */
const val TUCK_MS = 180

/**
 * A composer tool that steps aside for the text: while [hidden] it fades out and slides [slide] towards the end while
 * its width folds to [rest], in [TUCK_MS] with an ease-out, and comes back the same way. Under reduced motion it changes
 * at once. Only layout and drawing read the animation, so nothing recomposes per frame. A hidden tool is left out of the
 * accessibility tree; the caller also turns its button off.
 */
@Composable
fun Tucked(
    hidden: Boolean,
    modifier: Modifier = Modifier,
    slide: Dp = 16.dp,
    rest: Dp = 0.dp,
    content: @Composable () -> Unit,
) {
    val progress = animateFloatAsState(
        if (hidden) 1f else 0f,
        if (Mousse.reduceMotion) snap() else tween(TUCK_MS, easing = LinearOutSlowInEasing),
        label = "tuck",
    )
    Box(
        modifier
            .then(if (hidden) Modifier.clearAndSetSemantics { } else Modifier)
            .layout { measurable, constraints ->
                val p = progress.value
                val placeable = measurable.measure(constraints.copy(minWidth = 0))
                val folded = minOf(rest.roundToPx(), placeable.width)
                val width = (placeable.width + (folded - placeable.width) * p).roundToInt()
                val shift = slide.toPx() * p
                layout(width, placeable.height) {
                    placeable.placeWithLayer(0, 0) {
                        // Gone before it has moved far, so it never sits over the text that takes its place.
                        alpha = (1f - p * 1.6f).coerceAtLeast(0f)
                        translationX = shift
                    }
                }
            },
    ) { content() }
}

/** What the round button beside the composer does. */
enum class SendButtonKind(val label: String) { Send("Send"), Queue("Queue message"), Retry("Retry"), Stop("Stop"), Done("Done") }

/**
 * Desktop's round send button as WhatsApp's circle beside the field, at the field's height. Empty, it is a quiet raised
 * circle lit like the field; once there is something to send it is the accent gradient lit like desktop's (a sheen from
 * the top, a light top edge, a dark bottom edge and a soft accent glow). Stop, while a turn runs and nothing is typed,
 * is the raised circle with the accent's square. Done, while dictating, is desktop's recorder Done: the text colour with
 * a check.
 */
@Composable
fun SendButton(kind: SendButtonKind, ready: Boolean, busy: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    val filled = ready && kind != SendButtonKind.Stop && kind != SendButtonKind.Done
    val gradient = sendBrush()
    Box(
        modifier.size(MousseTokens.sendCircle)
            .then(
                when {
                    filled -> Modifier.shadow(6.dp, CircleShape, ambientColor = c.sendGlow, spotColor = c.sendGlow)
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
                    kind == SendButtonKind.Done -> Modifier.clip(CircleShape).background(if (busy) c.text.fade(0.12f) else c.text)
                    else -> Modifier.lit(CircleShape, c.raised, LitKind.Composer)
                },
            )
            .clip(CircleShape)
            .clickable(enabled = ready && !busy, role = Role.Button, onClickLabel = kind.label, onClick = onClick)
            .semantics { contentDescription = kind.label },
        contentAlignment = Alignment.Center,
    ) {
        when {
            busy -> Spinner(16.dp, if (filled) c.onAccent else c.textSecondary)
            // Desktop's square fills about a third of the circle.
            kind == SendButtonKind.Stop -> Icon(MousseIcons.stop, if (ready) c.accentText else c.textMuted, size = 38.dp)
            kind == SendButtonKind.Done -> Icon(MousseIcons.check, c.raised, size = 20.dp, weight = 2.4f)
            else -> Icon(
                if (kind == SendButtonKind.Retry) MousseIcons.refresh else MousseIcons.send,
                if (filled) c.onAccent else c.textMuted.fade(if (ready) 1f else 0.7f),
                size = 21.dp, weight = 2.2f,
            )
        }
    }
}

/**
 * A picture or file waiting to go with a message: a picture's preview, or a file's icon, name and size, with a button
 * that takes it out.
 */
@Composable
fun AttachmentChip(
    name: String,
    removable: Boolean,
    onRemove: () -> Unit,
    picture: ImageBitmap? = null,
    file: Boolean = false,
    detail: String? = null,
) {
    val c = Mousse.colors
    Box(Modifier.height(64.dp)) {
        if (file) {
            Row(
                Modifier.padding(top = 6.dp, end = 6.dp).height(58.dp).widthIn(max = 220.dp).clip(MousseShapes.control)
                    .background(c.sunken).padding(start = 10.dp, end = 14.dp)
                    .semantics(mergeDescendants = true) {},
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(MousseIcons.file, c.textSecondary, size = 20.dp)
                Spacer(Modifier.width(8.dp))
                Column {
                    Text(name, style = Mousse.type.subhead, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (detail != null) Text(detail, style = Mousse.type.caption, color = c.textSecondary, maxLines = 1)
                }
            }
        } else {
            Box(Modifier.padding(top = 6.dp, end = 6.dp).size(58.dp).clip(MousseShapes.control).background(c.sunken)
                .semantics { contentDescription = name }) {
                picture?.let { Image(it, null, Modifier.size(58.dp), contentScale = ContentScale.Crop) }
            }
        }
        if (removable) {
            Box(
                Modifier.align(Alignment.TopEnd).size(24.dp).clip(CircleShape).background(c.elevated)
                    .border(1.dp, c.lineStrong, CircleShape)
                    .clickable(role = Role.Button, onClickLabel = "Remove $name", onClick = onRemove)
                    .semantics { contentDescription = "Remove $name" },
                contentAlignment = Alignment.Center,
            ) { Icon(MousseIcons.close, c.text, size = 13.dp, weight = 2.4f) }
        }
    }
}

/** The row of attachments along the composer's top, scrolling sideways when they don't fit. */
@Composable
fun AttachmentRow(content: @Composable RowScope.() -> Unit) {
    Row(
        Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(start = 10.dp, end = 10.dp, top = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(MousseTokens.space2),
        content = content,
    )
}

/** One way to attach something: its icon, its name, and a line under it (what it takes, or why it can't be used). */
class AttachOption(
    val icon: MousseIcon,
    val title: String,
    val detail: String? = null,
    val enabled: Boolean = true,
    val onPick: () -> Unit,
)

/** The paperclip's sheet: Photos, Camera, Files. Picking one closes it first. */
@Composable
fun AttachSheet(options: List<AttachOption>, onDismiss: () -> Unit, title: String = "Attach") {
    MousseSheet(title, onDismiss) {
        AttachOptions(options) { option ->
            onDismiss()
            option.onPick()
        }
    }
}

/** The attach sheet's rows, one per way to attach something. */
@Composable
fun AttachOptions(options: List<AttachOption>, onPick: (AttachOption) -> Unit) {
    Column(Modifier.fillMaxWidth()) {
        for (option in options) AttachRow(option) { onPick(option) }
    }
}

@Composable
private fun AttachRow(option: AttachOption, onClick: () -> Unit) {
    val c = Mousse.colors
    Row(
        Modifier.fillMaxWidth()
            .padding(horizontal = MousseTokens.space2)
            .heightIn(min = 56.dp)
            .clip(MousseShapes.control)
            .clickable(enabled = option.enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = MousseTokens.space3, vertical = 8.dp)
            .semantics(mergeDescendants = true) {},
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconTile(option.icon, if (option.enabled) c.accentText else c.textMuted)
        Spacer(Modifier.width(MousseTokens.space3))
        Column(Modifier.weight(1f)) {
            Text(option.title, style = Mousse.type.body, color = if (option.enabled) c.text else c.textSecondary)
            if (option.detail != null) Text(option.detail, style = Mousse.type.footnote, color = c.textSecondary)
        }
    }
}
