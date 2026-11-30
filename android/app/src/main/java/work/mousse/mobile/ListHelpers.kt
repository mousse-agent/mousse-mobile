package work.mousse.mobile

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.rememberTopAppBarState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.text.SimpleDateFormat
import java.util.Locale
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import uniffi.mousse_mobile_core.CallFailureKind
import uniffi.mousse_mobile_core.ComputerStatus
import uniffi.mousse_mobile_core.ComputerStatusKind
import uniffi.mousse_mobile_core.MobileLists
import uniffi.mousse_mobile_core.MobileSessions
import uniffi.mousse_mobile_core.MobileThreadList
import uniffi.mousse_mobile_core.MobileThreadRow

internal data class ThreadStatus(val label: String, val tone: Tone, val icon: MousseIcon?)

/** The core's activity words, shown with desktop's status marks. */
internal fun threadStatus(activity: String?): ThreadStatus? = when (activity) {
    "Working" -> ThreadStatus("Working", Tone.Running, null)
    "Input" -> ThreadStatus("Needs you", Tone.NeedsYou, MousseIcons.question)
    "Waiting" -> ThreadStatus("Waiting", Tone.Neutral, MousseIcons.info)
    "Paused" -> ThreadStatus("Paused", Tone.Warning, MousseIcons.info)
    "Done" -> ThreadStatus("Done", Tone.Success, MousseIcons.check)
    "Failed" -> ThreadStatus("Failed", Tone.Danger, MousseIcons.alert)
    null -> null
    else -> ThreadStatus(activity, Tone.Neutral, null)
}

@Composable
internal fun StatusMark(status: ThreadStatus) {
    val icon = status.icon
    if (icon == null) Spinner(12.dp, status.tone.color()) else Icon(icon, status.tone.color(), size = 13.dp, weight = 2.2f)
}

private val isoFormats = listOf("yyyy-MM-dd'T'HH:mm:ss.SSSX", "yyyy-MM-dd'T'HH:mm:ssX", "yyyy-MM-dd")

/** "now", "5m", "3h", "2d", or a short date, like desktop's thread ages. */
internal fun relativeAge(iso: String?, now: Long = System.currentTimeMillis()): String? {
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
internal fun <T> LazyListScope.cardItems(items: List<T>, key: (T) -> Any, row: @Composable (T) -> Unit) {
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
internal fun listPadding(): PaddingValues {
    val insets = WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom).asPaddingValues()
    return PaddingValues(top = MousseTokens.space2, bottom = insets.calculateBottomPadding() + MousseTokens.space5)
}

internal val ComputerStatusKind.label: String get() = when (this) {
    ComputerStatusKind.ONLINE -> "Connected"
    ComputerStatusKind.CONNECTING -> "Connecting"
    ComputerStatusKind.OFFLINE -> "Offline"
    // Refused at the connection: the computer removed this phone's pairing.
    ComputerStatusKind.ACCESS_DENIED -> "No longer accepts this phone"
    ComputerStatusKind.UPDATE_NEEDED -> "Update needed"
}

internal val ComputerStatusKind.tone: Tone get() = when (this) {
    ComputerStatusKind.ONLINE -> Tone.Success
    ComputerStatusKind.CONNECTING -> Tone.Warning
    ComputerStatusKind.OFFLINE -> Tone.Neutral
    ComputerStatusKind.ACCESS_DENIED, ComputerStatusKind.UPDATE_NEEDED -> Tone.Danger
}

internal val CallFailureKind.label: String get() = when (this) {
    CallFailureKind.CONNECTING -> "Connecting"
    CallFailureKind.OFFLINE -> "Offline"
    CallFailureKind.BUSY -> "Busy"
    CallFailureKind.DID_NOT_ANSWER -> "Didn’t answer"
    CallFailureKind.ACCESS_DENIED -> "Access denied"
    CallFailureKind.UPDATE_NEEDED -> "Update needed"
    CallFailureKind.MAY_HAVE_HAPPENED -> "May have happened"
}

internal val CallFailureKind.tone: Tone get() = when (this) {
    CallFailureKind.CONNECTING, CallFailureKind.BUSY -> Tone.Warning
    CallFailureKind.OFFLINE, CallFailureKind.DID_NOT_ANSWER -> Tone.Neutral
    else -> Tone.Danger
}

internal val CallFailureKind.icon: MousseIcon get() = when (this) {
    CallFailureKind.ACCESS_DENIED -> MousseIcons.lock
    CallFailureKind.UPDATE_NEEDED -> MousseIcons.refresh
    CallFailureKind.OFFLINE, CallFailureKind.DID_NOT_ANSWER, CallFailureKind.CONNECTING -> MousseIcons.offline
    else -> MousseIcons.alert
}
