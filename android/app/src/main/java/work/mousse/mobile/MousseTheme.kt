package work.mousse.mobile

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.LocalTextSelectionColors
import androidx.compose.foundation.text.selection.TextSelectionColors
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.sp

internal data class MousseTypeSpec(val size: Float, val weight: Int, val lineHeight: Float, val tracking: Float)

/** Desktop's type, in Geist and Geist Mono, on the phone scale. Sizes are sp so they follow the font scale. */
@Immutable
internal class MousseType(private val sans: FontFamily, val mono: FontFamily) {
    private fun style(spec: MousseTypeSpec, family: FontFamily = sans) = TextStyle(
        fontFamily = family,
        fontWeight = FontWeight(spec.weight),
        fontSize = spec.size.sp,
        lineHeight = spec.lineHeight.sp,
        letterSpacing = spec.tracking.sp,
        lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
    )

    val largeTitle = style(MousseTypeSpecs.largeTitle)
    val title = style(MousseTypeSpecs.title)
    val headline = style(MousseTypeSpecs.headline)
    val rowTitle = style(MousseTypeSpecs.rowTitle)
    val body = style(MousseTypeSpecs.body)
    val bodyStrong = style(MousseTypeSpecs.bodyStrong)
    val callout = style(MousseTypeSpecs.callout)
    val subhead = style(MousseTypeSpecs.subhead)
    val footnote = style(MousseTypeSpecs.footnote)
    val caption = style(MousseTypeSpecs.caption)
    val code = style(MousseTypeSpecs.code, mono)
    val codeSmall = style(MousseTypeSpecs.codeSmall, mono)
}

internal val LocalMousseColors = staticCompositionLocalOf { mousseColors(dark = true) }
internal val LocalMousseType = staticCompositionLocalOf<MousseType> { error("MousseTheme is missing") }
internal val LocalReduceMotion = staticCompositionLocalOf { false }
internal val LocalStill = staticCompositionLocalOf { false }

internal object Mousse {
    val colors: MousseColors
        @Composable @ReadOnlyComposable get() = LocalMousseColors.current
    val type: MousseType
        @Composable @ReadOnlyComposable get() = LocalMousseType.current
    val reduceMotion: Boolean
        @Composable @ReadOnlyComposable get() = LocalReduceMotion.current

    /**
     * Whether decorative motion holds still: faces, sheens, shimmers and drifting bands. True when the system's
     * animations are off or battery saver is on. Progress (spinners, working dots) keeps moving under battery saver.
     */
    val still: Boolean
        @Composable @ReadOnlyComposable get() = LocalStill.current
}

internal object MousseShapes {
    val control = RoundedCornerShape(MousseTokens.radiusControl)
    val card = RoundedCornerShape(MousseTokens.radiusCard)
    val bubble = RoundedCornerShape(MousseTokens.radiusBubble)
    val composer = RoundedCornerShape(MousseTokens.radiusComposer)
    val code = RoundedCornerShape(MousseTokens.radiusCode)
    val small = RoundedCornerShape(MousseTokens.radiusSmall)
    val pill = RoundedCornerShape(percent = 50)
}

@Composable
internal fun MousseTheme(content: @Composable () -> Unit) {
    val context = LocalContext.current
    val colors = mousseColors(isSystemInDarkTheme())
    val type = remember(context) {
        val assets = context.assets
        MousseType(
            FontFamily(
                Font("fonts/Geist-Regular.ttf", assets, FontWeight.Normal),
                Font("fonts/Geist-Medium.ttf", assets, FontWeight.Medium),
                Font("fonts/Geist-SemiBold.ttf", assets, FontWeight.SemiBold),
                Font("fonts/Geist-SemiBold.ttf", assets, FontWeight.Bold),
            ),
            FontFamily(Font("fonts/GeistMono-Regular.ttf", assets, FontWeight.Normal)),
        )
    }
    val reduceMotion = remember(context) {
        Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    }
    val power = remember(context) { context.getSystemService(PowerManager::class.java) }
    var saving by remember(context) { mutableStateOf(power?.isPowerSaveMode == true) }
    DisposableEffect(context) {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context?, intent: Intent?) {
                saving = power?.isPowerSaveMode == true
            }
        }
        val filter = IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED)
        if (Build.VERSION.SDK_INT >= 33) context.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED)
        else context.registerReceiver(receiver, filter)
        onDispose { context.unregisterReceiver(receiver) }
    }
    val scheme = if (colors.dark) {
        darkColorScheme(
            primary = colors.accent, onPrimary = colors.onAccent, background = colors.canvas,
            onBackground = colors.text, surface = colors.canvas, onSurface = colors.text,
            surfaceContainer = colors.raised, surfaceContainerHigh = colors.elevated,
            surfaceContainerHighest = colors.elevated, surfaceVariant = colors.raised,
            onSurfaceVariant = colors.textSecondary, outline = colors.lineStrong, outlineVariant = colors.line,
            error = colors.danger, scrim = colors.scrim,
        )
    } else {
        lightColorScheme(
            primary = colors.accent, onPrimary = colors.onAccent, background = colors.canvas,
            onBackground = colors.text, surface = colors.canvas, onSurface = colors.text,
            surfaceContainer = colors.raised, surfaceContainerHigh = colors.elevated,
            surfaceContainerHighest = colors.elevated, surfaceVariant = colors.raised,
            onSurfaceVariant = colors.textSecondary, outline = colors.lineStrong, outlineVariant = colors.line,
            error = colors.danger, scrim = colors.scrim,
        )
    }
    MaterialTheme(
        colorScheme = scheme,
        typography = Typography(
            bodyLarge = type.body, bodyMedium = type.callout, bodySmall = type.footnote,
            titleLarge = type.title, titleMedium = type.headline, titleSmall = type.subhead,
            labelLarge = type.subhead, labelMedium = type.caption, labelSmall = type.caption,
            headlineSmall = type.title, headlineMedium = type.largeTitle,
        ),
        shapes = Shapes(small = MousseShapes.control, medium = MousseShapes.card, large = MousseShapes.composer),
    ) {
        CompositionLocalProvider(
            LocalMousseColors provides colors,
            LocalMousseType provides type,
            LocalReduceMotion provides reduceMotion,
            LocalStill provides (reduceMotion || saving),
            LocalTextStyle provides type.body,
            LocalContentColor provides colors.text,
            LocalTextSelectionColors provides TextSelectionColors(colors.accent, colors.accent.fade(0.32f)),
            content = content,
        )
    }
}
