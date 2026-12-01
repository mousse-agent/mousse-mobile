package work.mousse.mobile

import android.content.Context
import android.content.res.Configuration
import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import uniffi.mousse_mobile_core.InvitationArrival

/**
 * Debug-only demo mode: the real screens on fixture data, no paired computer needed.
 * Launch: adb shell am start -n work.mousse.mobile/.DemoActivity --es route home/bots --es theme dark
 * (or open the app with the string extra demo=1). Routes and extras: docs/agent-ui-loop.md.
 */
class DemoActivity : ComponentActivity() {
    private var showingPairing by mutableStateOf(false)
    private var pairing: PairingScreenState? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val dark = when (intent.getStringExtra("theme")) {
            "dark" -> true
            "light" -> false
            else -> null
        }
        enableEdgeToEdge(
            when (dark) {
                true -> SystemBarStyle.dark(Color.TRANSPARENT)
                false -> SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
                null -> SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT)
            },
        )
        val fontScale = intent.getStringExtra("font")?.toFloatOrNull()
        // dictation=os keeps the phone's own recognizer, to try it; else a fake hears a sentence.
        val dictation: (Context) -> DictationSource =
            if (intent.getStringExtra("dictation") == "os") { context -> OsDictationSource(context) } else { _ -> DemoDictationSource() }
        val world = DemoWorld.load(this, empty = intent.getStringExtra("world") == "empty")
        val parts = intent.getStringExtra("route").orEmpty().split('/').filter { it.isNotEmpty() }
        val firstStep = if (parts.firstOrNull() == "pairing") parts.getOrNull(1)?.let(DemoPairing::step) else null
        val screen = PairingScreenState(this, DemoPairing(firstStep ?: uniffi.mousse_mobile_core.PairingStep.Connecting), "Demo phone")
        pairing = screen
        val start = when {
            parts.firstOrNull() == "pairing" -> {
                showingPairing = true
                when {
                    parts.getOrNull(1) == "invite" -> screen.preview("mousse://pair#demo", InvitationArrival.LINK_OR_PASTE)
                    firstStep != null -> screen.connectDirect("192.168.1.20:47100", "ABCD1234EFGH")
                }
                HomeStart()
            }
            parts.isEmpty() || parts[0] == "home" -> when (parts.getOrNull(1)) {
                "bots" -> HomeStart(tab = TAB_BOTS)
                "usage" -> HomeStart(tab = TAB_USAGE)
                "archived" -> HomeStart(stack = listOf(Above.Archived.route))
                "select" -> HomeStart(selecting = 2)
                "filter" -> HomeStart(filter = parts.getOrNull(2) ?: FILTER_ALL)
                "project" -> HomeStart(filter = "p:" + parts.drop(2).joinToString("/"))
                else -> HomeStart()
            }
            parts[0] == "new" -> HomeStart(newThread = true, newProject = parts.getOrNull(1))
            parts[0] == "settings" || parts[0] == "computers" -> HomeStart(
                stack = listOfNotNull(Above.Settings.route, parts.getOrNull(1)?.let { Above.Computer(it).route }),
            )
            else -> {
                val computer = parts[0]
                val id = parts.getOrNull(2).orEmpty()
                when (parts.getOrNull(1)) {
                    "thread" -> HomeStart(stack = listOf(Above.Thread(computer, id, world.threadTitle(id)).route))
                    "bot" -> HomeStart(tab = TAB_BOTS, stack = listOf(Above.Bot(computer, id, world.botName(computer, id)).route))
                    else -> HomeStart()
                }
            }
        }
        setContent {
            DemoLooks(dark, fontScale) {
                if (parts.firstOrNull() == "components") {
                    Gallery(parts.getOrNull(1), dictation)
                } else if (parts.firstOrNull() == "icons") {
                    MousseTheme { IconCatalogue(parts.getOrNull(1)) }
                } else {
                    // studio/bot/b-plusie/<section> opens the bot's panel there; …/mini shows the browser's small window.
                    // …/actions/<state> opens a chat with its message actions under way (select, select2, reply, quote,
                    // text, speak, react), on its newest messages.
                    val actions = parts.getOrNull(4)?.takeIf { parts.getOrNull(3) == "actions" }
                    val panel = parts.getOrNull(3)?.takeIf { parts.getOrNull(1) == "bot" && actions == null }
                    CompositionLocalProvider(
                        LocalCoreObjects provides world.core, LocalBotPanelStart provides panel,
                        LocalMessageActionsStart provides actions,
                        LocalDictationSource provides dictation,
                    ) {
                        MousseApp(screen, world.sessions, showingPairing, { showingPairing = it }, start = start)
                    }
                }
            }
        }
    }

    override fun onDestroy() {
        pairing?.close()
        super.onDestroy()
    }
}

/** The UI library's component gallery, themed and with a sheet layer like the app's root. */
@Composable
private fun Gallery(section: String?, dictation: (Context) -> DictationSource) {
    MousseTheme {
        val sheets = remember { SheetHost() }
        CompositionLocalProvider(LocalSheetHost provides sheets, LocalDictationSource provides dictation) {
            Box(Modifier.fillMaxSize().background(Mousse.colors.canvas)) {
                ComponentGallery(section)
                SheetLayer(sheets)
            }
        }
    }
}

@Composable
private fun DemoLooks(dark: Boolean?, fontScale: Float?, content: @Composable () -> Unit) {
    val configuration = LocalConfiguration.current
    val themed = if (dark == null) configuration else Configuration(configuration).apply {
        uiMode = (uiMode and Configuration.UI_MODE_NIGHT_MASK.inv()) or
            (if (dark) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO)
    }
    val density = LocalDensity.current
    CompositionLocalProvider(
        LocalConfiguration provides themed,
        LocalDensity provides if (fontScale == null) density else Density(density.density, fontScale),
        content = content,
    )
}
