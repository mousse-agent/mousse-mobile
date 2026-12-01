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
import java.text.DateFormat
import java.util.Date
import uniffi.mousse_mobile_core.ComputerStatus
import uniffi.mousse_mobile_core.MobileConnectionInfo
import uniffi.mousse_mobile_core.MobileConnectionPath
import uniffi.mousse_mobile_core.MobileDirectKind
import uniffi.mousse_mobile_core.MobileDirectProblem
import uniffi.mousse_mobile_core.MobilePathChange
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
    var details by remember { mutableStateOf(emptyList<String>()) }
    var relayed by remember { mutableStateOf(false) }
    var report by remember { mutableStateOf("") }
    LaunchedEffect(computer.identity) {
        while (true) {
            val link = runCatching { sessions.connections() }.getOrNull()?.find { it.identity == computer.identity }
            val lines = connectionLines(link)
            path = lines.first()
            details = lines.drop(1)
            relayed = link?.path == MobileConnectionPath.RELAY
            report = runCatching { perfReport() }.getOrDefault("")
            delay(1000)
        }
    }
    MousseSheet("Connection and speed", onDismiss = { open = false }) {
        Column(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space5)) {
            // In the content, not the sheet's subtitle: the content follows the state as it changes.
            Text(path, style = Mousse.type.callout, color = Mousse.colors.text,
                modifier = Modifier.padding(bottom = MousseTokens.space2))
            for (line in details) {
                Text(line, style = Mousse.type.subhead, color = Mousse.colors.textSecondary,
                    modifier = Modifier.padding(bottom = MousseTokens.space2))
            }
            if (relayed) {
                MousseButton("Look for it on this network", { runCatching { sessions.lookForDirect() } },
                    Modifier.fillMaxWidth().padding(bottom = MousseTokens.space2))
            }
            CopyButton("Copy speed log") { (listOf(path) + details + report).joinToString("\n") }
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

/** The path (with the connect time), when and why it last changed, and on the relay why it is not direct. */
internal fun connectionLines(link: MobileConnectionInfo?): List<String> {
    val path = when (link?.path) {
        MobileConnectionPath.DIRECT -> when (link.directKind) {
            MobileDirectKind.SAME_NETWORK -> "Direct (same Wi-Fi)"
            MobileDirectKind.TAILNET -> "Direct (Tailscale)"
            MobileDirectKind.INTERNET -> "Direct (internet)"
            MobileDirectKind.TUNNEL -> "Direct (tunnel)"
            null -> "Direct"
        }
        MobileConnectionPath.RELAY -> "Relay"
        null -> "Not connected"
    } + (link?.connectMs?.let { " · connected in $it ms" } ?: "")
    val lines = mutableListOf(path)
    val at = link?.changedAtMs
    val change = link?.change
    if (at != null && change != null) {
        val time = DateFormat.getTimeInstance(DateFormat.MEDIUM).format(Date(at.toLong()))
        val why = when (change) {
            MobilePathChange.CONNECTED -> "connected"
            MobilePathChange.NETWORK_CHANGED -> "connected after the network changed"
            MobilePathChange.FOUND_DIRECT -> "moved off the relay: found the computer directly"
            MobilePathChange.DIRECT_LOST -> "back on the relay: the direct path ended"
        }
        lines += "Since $time, $why"
    }
    if (link?.path == MobileConnectionPath.RELAY) {
        lines += "Direct: " + when (link.directProblem) {
            MobileDirectProblem.LOOKING, null -> "looking for it on this network…"
            MobileDirectProblem.NO_ADDRESS ->
                "not found on this network. On the computer, turn on Settings › Reach › Same Wi-Fi or network."
            MobileDirectProblem.NO_LOCAL_NETWORK -> "this phone is not on Wi-Fi."
            MobileDirectProblem.PERMISSION_NEEDED, MobileDirectProblem.PERMISSION_DENIED ->
                "local network access is off for Mousse."
            MobileDirectProblem.NO_ANSWER ->
                "found, but it did not answer. Let Mousse through the computer's firewall (a private network), " +
                    "and check that this Wi-Fi lets devices reach each other."
            MobileDirectProblem.RELAY_FASTER -> "a direct path answered, but the relay is faster."
            MobileDirectProblem.UNSTABLE -> "the direct path kept dropping. Trying again later."
        }
    }
    return lines
}
