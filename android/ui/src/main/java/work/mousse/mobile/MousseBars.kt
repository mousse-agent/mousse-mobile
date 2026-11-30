package work.mousse.mobile

import android.content.res.Configuration
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LargeTopAppBar
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.TopAppBarScrollBehavior
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** The top bar for list screens: a large title that collapses as the list scrolls (Material's native behaviour). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LargeTitleBar(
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
fun DetailBar(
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

/** The screen background with edge-to-edge content; children decide their own insets. */
@Composable
fun Screen(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(
        modifier.fillMaxSize().background(Mousse.colors.canvas)
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)),
        content = content,
    )
}

/** True while the keyboard is up in landscape, where only a strip of the screen stays above it. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun typingInLandscape(): Boolean =
    WindowInsets.isImeVisible && LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE
