package work.mousse.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import java.text.SimpleDateFormat
import java.util.Locale

/** A thread's status as desktop shows it: a word, its tone, and its mark (a spinner when [icon] is null). */
data class ThreadStatus(val label: String, val tone: Tone, val icon: MousseIcon?)

@Composable
fun StatusMark(status: ThreadStatus) {
    val icon = status.icon
    if (icon == null) Spinner(12.dp, status.tone.color()) else Icon(icon, status.tone.color(), size = 13.dp, weight = 2.2f)
}

private val isoFormats = listOf("yyyy-MM-dd'T'HH:mm:ss.SSSX", "yyyy-MM-dd'T'HH:mm:ssX", "yyyy-MM-dd")

/** "now", "5m", "3h", "2d", or a short date, like desktop's thread ages. */
fun relativeAge(iso: String?, now: Long = System.currentTimeMillis()): String? {
    if (iso == null) return null
    val time = isoFormats.firstNotNullOfOrNull { pattern ->
        runCatching { SimpleDateFormat(pattern, Locale.US).apply { timeZone = java.util.TimeZone.getTimeZone("UTC") }.parse(iso)?.time }.getOrNull()
    } ?: return null
    val minutes = (now - time) / 60_000
    return when {
        minutes < 1 -> "now"
        minutes < 60 -> "${minutes}m"
        minutes < 24 * 60 -> "${minutes / 60}h"
        minutes < 7 * 24 * 60 -> "${minutes / (24 * 60)}d"
        else -> SimpleDateFormat("d MMM", Locale.getDefault()).format(java.util.Date(time))
    }
}

/** Rows that share one card surface: rounded ends, hairlines between. */
fun <T> LazyListScope.cardItems(items: List<T>, key: (T) -> Any, row: @Composable (T) -> Unit) {
    itemsIndexed(items, key = { _, item -> key(item) }) { index, item ->
        val first = index == 0
        val last = index == items.lastIndex
        val shape = RoundedCornerShape(
            topStart = if (first) MousseTokens.radiusCard else 0.dp, topEnd = if (first) MousseTokens.radiusCard else 0.dp,
            bottomStart = if (last) MousseTokens.radiusCard else 0.dp, bottomEnd = if (last) MousseTokens.radiusCard else 0.dp,
        )
        Column(Modifier.padding(horizontal = MousseTokens.space4).clip(shape).background(Mousse.colors.raised)) {
            row(item)
            if (!last) Hairline(inset = MousseTokens.space4)
        }
    }
}

@Composable
fun listPadding(): PaddingValues {
    val insets = WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom).asPaddingValues()
    return PaddingValues(top = MousseTokens.space2, bottom = insets.calculateBottomPadding() + MousseTokens.space5)
}
