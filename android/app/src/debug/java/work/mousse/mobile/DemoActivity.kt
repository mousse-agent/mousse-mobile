package work.mousse.mobile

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
 * Launch: adb shell am start -n work.mousse.mobile/.DemoActivity --es route studio/bot/b-plusie --es theme dark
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
                ListsStart()
            }
            parts.isEmpty() || parts[0] == "computers" -> ListsStart()
            else -> {
                val computer = parts[0]
                val id = parts.getOrNull(2)
                when (parts.getOrNull(1)) {
                    "thread" -> ListsStart(computer, thread = id, threadTitle = id?.let(world::threadTitle).orEmpty())
                    "bots" -> ListsStart(computer, bots = true)
                    "bot" -> ListsStart(computer, bots = true, bot = id, botName = id?.let { world.botName(computer, it) }.orEmpty())
                    "new" -> ListsStart(computer, newThread = true)
                    else -> ListsStart(computer)
                }
            }
        }
        setContent {
            DemoLooks(dark, fontScale) {
                if (parts.firstOrNull() == "components") {
                    Gallery(parts.getOrNull(1))
                } else {
                    // studio/bot/b-plusie/<section> opens the bot's panel there; …/mini shows the browser's small window.
                    val panel = parts.getOrNull(3)?.takeIf { parts.getOrNull(1) == "bot" }
                    CompositionLocalProvider(LocalCoreObjects provides world.core, LocalBotPanelStart provides panel) {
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
private fun Gallery(section: String?) {
    MousseTheme {
        val sheets = remember { SheetHost() }
        CompositionLocalProvider(LocalSheetHost provides sheets) {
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
