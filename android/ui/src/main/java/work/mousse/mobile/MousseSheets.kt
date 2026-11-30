package work.mousse.mobile

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.slideInVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** Where sheets draw: above every screen, in the app's own window, so they move with the keyboard like the composer. */
class SheetHost {
    var shown by mutableStateOf<Pair<Any, @Composable () -> Unit>?>(null)
}

val LocalSheetHost = staticCompositionLocalOf { SheetHost() }

/** Draws the open sheet, if any; placed last in the app's root so it covers the screens. */
@Composable
fun SheetLayer(host: SheetHost) {
    host.shown?.second?.invoke()
}

/**
 * A bottom sheet on desktop's elevated surface: a short handle, a title, an optional line under it, then the content.
 * Tapping outside or Back closes it.
 */
@Composable
fun MousseSheet(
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
fun ChoiceRow(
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

/** A quiet line inside a sheet: a note, an empty result, or a refusal. */
@Composable
fun SheetNote(text: String, modifier: Modifier = Modifier, tone: Tone = Tone.Neutral) {
    Text(text, style = Mousse.type.callout, color = tone.color(),
        modifier = modifier.fillMaxWidth().padding(horizontal = MousseTokens.space5, vertical = MousseTokens.space3))
}
