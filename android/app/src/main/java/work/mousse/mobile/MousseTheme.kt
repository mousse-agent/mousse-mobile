package work.mousse.mobile

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp

internal object MousseSpacing {
    val small = 8.dp
    val inset = 16.dp
    val card = RoundedCornerShape(12.dp)
    val bubble = RoundedCornerShape(16.dp)
}

private val dark = darkColorScheme(
    primary = Color(0xFFC5A7D9), onPrimary = Color(0xFF15121B),
    background = Color.Black, onBackground = Color(0xFFE6E6E6),
    surface = Color.Black, onSurface = Color(0xFFE6E6E6),
    surfaceContainer = Color(0xFF121212), surfaceContainerHigh = Color(0xFF1A1A1A),
    surfaceVariant = Color(0xFF121212), onSurfaceVariant = Color(0xFFA3A3A3),
    primaryContainer = Color(0xFF1C1C1C), onPrimaryContainer = Color(0xFFE6E6E6),
    outline = Color(0xFF777777), outlineVariant = Color(0xFF242424),
    error = Color(0xFFF26D7D), onError = Color(0xFF331118),
)

private val light = lightColorScheme(
    primary = Color(0xFF63448B), onPrimary = Color.White,
    background = Color(0xFFF4EEF8), onBackground = Color(0xFF1A1A1A),
    surface = Color(0xFFF4EEF8), onSurface = Color(0xFF1A1A1A),
    surfaceContainer = Color(0xFFEBE3F2), surfaceContainerHigh = Color(0xFFE2D8EC),
    surfaceVariant = Color(0xFFEBE3F2), onSurfaceVariant = Color(0xFF59525F),
    primaryContainer = Color.White, onPrimaryContainer = Color(0xFF1A1A1A),
    outline = Color(0xFF796B83), outlineVariant = Color(0xFFD7CBE0),
    error = Color(0xFFAA2541), onError = Color.White,
)

@Composable
internal fun MousseTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = if (isSystemInDarkTheme()) dark else light,
        shapes = Shapes(
            small = RoundedCornerShape(8.dp),
            medium = MousseSpacing.card,
            large = MousseSpacing.bubble,
        ),
        content = content,
    )
}
