package work.mousse.mobile

import android.os.Process
import android.os.SystemClock
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import uniffi.mousse_mobile_core.ComputerStatus
import uniffi.mousse_mobile_core.MobileConnectionPath
import uniffi.mousse_mobile_core.MobileSessions
import uniffi.mousse_mobile_core.perfBegin
import uniffi.mousse_mobile_core.perfEnd
import uniffi.mousse_mobile_core.perfMark
import uniffi.mousse_mobile_core.perfReport

/**
 * The app's own timing marks. The core times connecting and each screen's reads; the
 * app adds cold start, from the process starting to home showing threads. Each mark
 * also goes to logcat under `MoussePerf`.
 */
internal object Speed {
    private var coldStart: ULong? = null

    fun processStarted() {
        if (coldStart != null) return
        val ago = (SystemClock.uptimeMillis() - Process.getStartUptimeMillis()).coerceAtLeast(0)
        coldStart = runCatching { perfBegin("cold start", "", ago.toULong()) }.getOrNull()
    }

    fun coldStartMark(name: String, last: Boolean = false) {
        val span = coldStart ?: return
        runCatching { perfMark(span, name) }
        if (last) {
            runCatching { perfEnd(span) }
            coldStart = null
        }
    }
}

/** How this phone reaches the computer, and the speed log, with a copy button. */
@Composable
internal fun ConnectionAndSpeed(sessions: MobileSessions, computer: ComputerStatus) {
    var open by remember(computer.identity) { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4, vertical = MousseTokens.space2)) {
        GroupCard {
            ListRow("Connection and speed", leading = { IconTile(MousseIcons.link) }, onClick = { open = true },
                trailing = { Chevron() })
        }
    }
    if (!open) return
    var path by remember { mutableStateOf("") }
    var report by remember { mutableStateOf("") }
    LaunchedEffect(computer.identity) {
        while (true) {
            val link = runCatching { sessions.connections() }.getOrNull()?.find { it.identity == computer.identity }
            path = when {
                link?.path == MobileConnectionPath.DIRECT -> "Direct"
                link?.path == MobileConnectionPath.RELAY && link.directFailed -> "Relay (no direct route answered)"
                link?.path == MobileConnectionPath.RELAY -> "Relay"
                else -> "Not connected"
            } + (link?.connectMs?.let { " · connected in $it ms" } ?: "")
            report = runCatching { perfReport() }.getOrDefault("")
            delay(1000)
        }
    }
    MousseSheet("Connection and speed", onDismiss = { open = false }, subtitle = path) {
        Column(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space5)) {
            CopyButton("Copy speed log") { "$path\n$report" }
            Text(
                report,
                style = Mousse.type.footnote.copy(fontFamily = FontFamily.Monospace),
                color = Mousse.colors.textSecondary,
                modifier = Modifier.fillMaxWidth().heightIn(max = 420.dp).padding(top = MousseTokens.space2)
                    .verticalScroll(rememberScrollState()).horizontalScroll(rememberScrollState()),
            )
        }
    }
}
