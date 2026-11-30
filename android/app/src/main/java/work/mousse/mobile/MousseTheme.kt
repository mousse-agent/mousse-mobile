package work.mousse.mobile

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

internal object MousseSpacing {
    val small = MousseTokens.gap
    val inset = MousseTokens.inset
    val card = RoundedCornerShape(MousseTokens.cardRadius)
    val bubble = RoundedCornerShape(MousseTokens.bubbleRadius)
}

private val dark = darkColorScheme(
    primary = MousseTokens.darkAccent, onPrimary = Color(0xFF15121B),
    background = MousseTokens.darkCanvas, onBackground = Color(0xFFE6E6E6),
    surface = MousseTokens.darkCanvas, onSurface = Color(0xFFE6E6E6),
    surfaceContainer = MousseTokens.darkRaised, surfaceContainerHigh = Color(0xFF1A1A1A),
    surfaceVariant = MousseTokens.darkRaised, onSurfaceVariant = Color(0xFFA3A3A3),
    primaryContainer = MousseTokens.darkBubble, onPrimaryContainer = Color(0xFFE6E6E6),
    outline = Color(0xFF777777), outlineVariant = Color(0xFF242424),
    error = Color(0xFFF26D7D), onError = Color(0xFF331118),
)

private val light = lightColorScheme(
    primary = MousseTokens.lightAccent, onPrimary = Color.White,
    background = MousseTokens.lightCanvas, onBackground = Color(0xFF1A1A1A),
    surface = MousseTokens.lightCanvas, onSurface = Color(0xFF1A1A1A),
    surfaceContainer = MousseTokens.lightRaised, surfaceContainerHigh = Color(0xFFE2D8EC),
    surfaceVariant = MousseTokens.lightRaised, onSurfaceVariant = Color(0xFF59525F),
    primaryContainer = MousseTokens.lightBubble, onPrimaryContainer = Color(0xFF1A1A1A),
    outline = Color(0xFF796B83), outlineVariant = Color(0xFFD7CBE0),
    error = Color(0xFFAA2541), onError = Color.White,
)

@Composable
internal fun MousseTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = if (isSystemInDarkTheme()) dark else light,
        shapes = Shapes(
            small = RoundedCornerShape(MousseTokens.gap),
            medium = MousseSpacing.card,
            large = MousseSpacing.bubble,
        ),
        content = content,
    )
}
