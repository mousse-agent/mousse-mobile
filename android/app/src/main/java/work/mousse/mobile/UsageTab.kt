package work.mousse.mobile

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import uniffi.mousse_mobile_core.MobileHome
import uniffi.mousse_mobile_core.MobileHomeView
import uniffi.mousse_mobile_core.MobileUsageLimit
import uniffi.mousse_mobile_core.MobileUsageProvider
import uniffi.mousse_mobile_core.MobileUsageReading
import uniffi.mousse_mobile_core.MobileUsageView

/**
 * Usage at a glance: how much is left of each provider's limits and when they reset, the tightest first, from the bots
 * each connected computer shares with this phone (the only usage a computer tells a phone today). Each computer's own
 * reading is a quiet line under its provider.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun UsageTab(view: MobileHomeView, home: MobileHome) {
    var usage by remember(home) { mutableStateOf<MobileUsageView?>(home.savedUsage()) }
    var reading by remember { mutableStateOf(false) }
    var attempt by remember { mutableIntStateOf(0) }
    val online = view.computers.count { it.kind == uniffi.mousse_mobile_core.ComputerStatusKind.ONLINE }
    LaunchedEffect(home, attempt, online) {
        reading = true
        usage = home.usage()
        reading = false
    }
    val now = rememberNow()
    val current = usage
    val several = view.computers.size > 1
    PullToRefreshBox(reading && current != null, onRefresh = { attempt++ }, Modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = MousseTokens.space2, bottom = MousseTokens.space6)) {
            when {
                current == null -> item(key = "loading") { SkeletonRows(3, leading = false) }
                current.providers.isEmpty() -> item(key = "empty") {
                    BrandEmpty("No usage to show yet",
                        "Limits show here from the bots your computers share with this phone.")
                }
            }
            items(current?.providers.orEmpty(), key = { it.provider }) { provider ->
                ProviderCard(provider, now, several)
            }
            if (current != null && current.providers.isNotEmpty()) item(key = "source") {
                Text("From the bots each computer shares with this phone.", style = Mousse.type.footnote,
                    color = Mousse.colors.textMuted, modifier = Modifier.padding(horizontal = MousseTokens.space5, vertical = MousseTokens.space3))
            }
            current?.silent?.takeIf { it.isNotEmpty() }?.let { silent ->
                item(key = "silent") {
                    Text("Nothing from ${silent.joinToString(", ")}", style = Mousse.type.footnote, color = Mousse.colors.textMuted,
                        modifier = Modifier.padding(horizontal = MousseTokens.space5))
                }
            }
        }
    }
}

@Composable
private fun ProviderCard(provider: MobileUsageProvider, now: Long, several: Boolean) {
    val c = Mousse.colors
    val newest = provider.readings.first()
    GroupCard(Modifier.padding(horizontal = MousseTokens.space4, vertical = 6.dp)) {
        Column(Modifier.fillMaxWidth().padding(MousseTokens.space4)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(providerIcon(provider.provider), c.text, size = 20.dp)
                Spacer(Modifier.width(MousseTokens.space2))
                Text(provider.name, style = Mousse.type.headline, color = c.text, modifier = Modifier.weight(1f))
                provider.tightest?.let { Text("${it.left.roundToInt()}% left", style = Mousse.type.subhead.copy(fontWeight = FontWeight.SemiBold), color = shareInk(it.left)) }
            }
            Spacer(Modifier.height(MousseTokens.space3))
            for (limit in newest.usage.limits) {
                LimitRow(limit, now)
                Spacer(Modifier.height(MousseTokens.space3))
            }
            newest.usage.budgetLeft?.let { left ->
                LimitRow(MobileUsageLimit("Budget", left, null), now)
                Spacer(Modifier.height(MousseTokens.space3))
            }
            if (newest.usage.limits.isEmpty() && newest.usage.budgetLeft == null) {
                Text(stateWords(newest.usage.state), style = Mousse.type.callout, color = c.textSecondary)
                Spacer(Modifier.height(MousseTokens.space2))
            }
            for (reading in provider.readings) ReadingLine(reading, now, several, reading !== newest)
        }
    }
}

@Composable
private fun LimitRow(limit: MobileUsageLimit, now: Long) {
    val c = Mousse.colors
    Column {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(limit.label, style = Mousse.type.callout, color = c.text, modifier = Modifier.weight(1f))
            Text("${limit.left.roundToInt()}% left", style = Mousse.type.footnote, color = c.textSecondary)
            limit.resetsAt?.let {
                Text(" · resets ${untilWords(it, now)}", style = Mousse.type.footnote, color = c.textMuted)
            }
        }
        Spacer(Modifier.height(6.dp))
        ShareMeter(limit.left)
    }
}

/** A quiet line per computer: where the reading came from and when; another computer's own numbers when they differ. */
@Composable
private fun ReadingLine(reading: MobileUsageReading, now: Long, several: Boolean, other: Boolean) {
    val c = Mousse.colors
    val words = buildList {
        if (several) add(reading.computerName)
        add("via ${reading.bot}")
        reading.usage.readAt?.let { add("read ${agoWords(it, now)}") }
        reading.usage.accounts?.takeIf { it.size == 2 && it[1] > 1u }?.let { add("${it[0]} of ${it[1]} sign-ins") }
        if (other) reading.usage.limits.minByOrNull { it.left }?.let { add("${it.label} ${it.left.roundToInt()}% left") }
    }
    Row(Modifier.padding(top = 2.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(MousseIcons.computer, c.textMuted, size = 13.dp)
        Spacer(Modifier.width(6.dp))
        Text(words.joinToString(" · "), style = Mousse.type.caption, color = c.textMuted, maxLines = 1)
    }
}

@Composable
private fun shareInk(left: Double) = when {
    left <= 10 -> Mousse.colors.danger
    left <= 25 -> Mousse.colors.warning
    else -> Mousse.colors.textSecondary
}

private fun stateWords(state: String) = when (state) {
    "reading" -> "Reading…"
    "no_info" -> "This provider reports no limits."
    "read_failed" -> "Couldn’t read it last time."
    else -> "Nothing to show."
}
