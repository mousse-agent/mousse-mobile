package work.mousse.mobile

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import uniffi.mousse_mobile_core.ComputerStatusKind
import uniffi.mousse_mobile_core.MobileHomeView
import uniffi.mousse_mobile_core.MobileReach
import uniffi.mousse_mobile_core.MobileSessions
import uniffi.mousse_mobile_core.engineProtocol

/** Settings: Connections first (every paired computer, how it is reached, pair another), then About. */
@Composable
internal fun SettingsScreen(
    sessions: MobileSessions,
    view: MobileHomeView,
    back: () -> Unit,
    pair: () -> Unit,
    openComputer: (String) -> Unit,
) {
    val core = LocalCoreObjects.current
    Screen {
        DetailBar("Settings", back)
        LazyColumn(Modifier.fillMaxSize(), contentPadding = listPadding()) {
            item(key = "connections") { SectionLabel("Connections") }
            cardItems(view.computers, key = { it.id }) { computer ->
                val reach = remember(computer.id) { core.reach(sessions, computer.id) }
                ListRow(
                    computer.name,
                    onClick = { openComputer(computer.id) },
                    leading = { IconTile(MousseIcons.computer, if (computer.kind == ComputerStatusKind.ONLINE) Mousse.colors.accentText else Mousse.colors.textMuted) },
                    detail = {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            StatusChip(computer.kind.label, computer.kind.tone)
                            reachWords(reach)?.let {
                                Spacer(Modifier.width(8.dp))
                                Text(it, style = Mousse.type.footnote, color = Mousse.colors.textSecondary, maxLines = 1)
                            }
                        }
                    },
                    trailing = { Chevron() },
                )
            }
            item(key = "pair") {
                Column(Modifier.padding(top = if (view.computers.isEmpty()) 0.dp else MousseTokens.space3)) {
                    GroupCard(Modifier.padding(horizontal = MousseTokens.space4)) {
                        ListRow("Pair another computer", onClick = pair, leading = { IconTile(MousseIcons.plus) },
                            titleColor = Mousse.colors.accentText)
                    }
                }
            }
            item(key = "about") { SectionLabel("About") }
            item(key = "about-card") {
                GroupCard(Modifier.padding(horizontal = MousseTokens.space4)) {
                    ListRow("Version", trailing = { Text(BuildConfig.VERSION_NAME, style = Mousse.type.callout, color = Mousse.colors.textSecondary) })
                    Hairline(inset = MousseTokens.space4)
                    ListRow("Connection protocol", trailing = { Text(engineProtocol(), style = Mousse.type.callout, color = Mousse.colors.textSecondary) })
                }
            }
        }
    }
}

/** How a computer is reached, in a few words: the route that connected last first. */
internal fun reachWords(reach: List<MobileReach>): String? {
    val kinds = reach.sortedByDescending { it.last }.map {
        when (it.kind) {
            "network" -> "Same network"
            "tunnel" -> "Tunnel"
            "relay" -> "Relay"
            else -> it.kind
        }
    }.distinct()
    return kinds.takeIf { it.isNotEmpty() }?.joinToString(" · ")
}

/** One computer: its state, how this phone reaches it, what the home shows of it, and Forget. */
@Composable
internal fun ComputerScreen(sessions: MobileSessions, view: MobileHomeView, id: String, back: () -> Unit) {
    val core = LocalCoreObjects.current
    val computer = view.computers.firstOrNull { it.id == id }
    if (computer == null) {
        // Forgotten: nothing left to show.
        androidx.compose.runtime.LaunchedEffect(Unit) { back() }
        return
    }
    val reach = remember(id) { core.reach(sessions, id) }
    val now = rememberNow()
    Screen {
        DetailBar(computer.name, back, subtitle = {
            Text(computer.kind.label, style = Mousse.type.caption, color = computer.kind.tone.color())
        })
        LazyColumn(Modifier.fillMaxSize(), contentPadding = listPadding()) {
            item(key = "reach-label") { SectionLabel("Reached by") }
            if (reach.isEmpty()) item(key = "reach-none") { SheetNote("No saved route.") }
            cardItems(reach, key = { it.kind + it.host }) { route ->
                ListRow(
                    reachWords(listOf(route)).orEmpty(),
                    detail = { Text(route.host, style = Mousse.type.footnote, color = Mousse.colors.textSecondary, maxLines = 1) },
                    leading = { IconTile(if (route.kind == "network") MousseIcons.computer else MousseIcons.link) },
                    trailing = { if (route.last) Text("Last used", style = Mousse.type.caption, color = Mousse.colors.textMuted) },
                )
            }
            item(key = "home-label") { SectionLabel("On the home") }
            item(key = "home-card") {
                GroupCard(Modifier.padding(horizontal = MousseTokens.space4)) {
                    ListRow("Threads", trailing = { Text(computer.threads.toString(), style = Mousse.type.callout, color = Mousse.colors.textSecondary) })
                    computer.savedAt?.let { at ->
                        Hairline(inset = MousseTokens.space4)
                        ListRow("Showing a saved copy", detail = {
                            Text("Saved ${agoWords(at, now)}", style = Mousse.type.footnote, color = Mousse.colors.textSecondary)
                        })
                    }
                }
            }
            item(key = "forget") {
                Column(Modifier.padding(top = MousseTokens.space6)) {
                    ConnectionAndSpeed(sessions, computer.status())
                    ForgetComputerButton(sessions, computer.status(), back)
                }
            }
        }
    }
}
