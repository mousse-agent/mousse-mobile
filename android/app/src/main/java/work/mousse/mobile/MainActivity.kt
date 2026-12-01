package work.mousse.mobile

import android.content.Intent
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import java.io.File
import uniffi.mousse_mobile_core.IdentityException
import uniffi.mousse_mobile_core.InvitationArrival
import uniffi.mousse_mobile_core.MobilePairing
import uniffi.mousse_mobile_core.MobileSessions

class MainActivity : ComponentActivity() {
    private val identity by lazy { runCatching { openMobileIdentity(this) } }
    private var pairing: PairingScreenState? = null
    private var showingPairing by mutableStateOf(false)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Speed.processStarted()
        if (BuildConfig.DEBUG && intent.getStringExtra("demo") != null) {
            // Debug-only fixture mode for the agent UI loop (docs/agent-ui-loop.md).
            startActivity(Intent(intent).setClassName(this, "work.mousse.mobile.DemoActivity"))
            finish()
            return
        }
        enableEdgeToEdge()
        if (savedInstanceState == null) Thread { sweepPickedFiles(cacheDir) }.start()
        if (BuildConfig.DEBUG && intent.getBooleanExtra("test-pair-with-ip", false)) {
            android.system.Os.setenv("MOUSSE_NET_TEST_HELLO_MINOR", "4", true)
        }
        val activeIdentity = identity.getOrNull()
        if (BuildConfig.DEBUG && activeIdentity != null &&
            intent.getBooleanExtra("check-identity", false)
        ) {
            val other = AndroidIdentitySigner("work.mousse.mobile.identity.control")
            try {
                activeIdentity.checkSessionPin(other.publicKeySec1())
                error("Wrong key accepted")
            } catch (_: IdentityException.WrongIdentity) {
                File(noBackupFilesDir, "caller/identity-check").writeText(activeIdentity.fingerprint())
            }
        }
        val screen = activeIdentity?.let {
            runCatching { PairingScreenState(this, MobilePairing(it), Build.MODEL) }.getOrNull()
        }
        val sessions = activeIdentity?.let {
            runCatching { MobileSessions(it, Build.MODEL) }.getOrNull()
        }
        sessions?.let { lifecycle.addObserver(SessionSignals(this, it)) }
        showingPairing = savedInstanceState?.getBoolean("showingPairing") == true
        pairing = screen
        receiveLink(intent)
        setContent {
            MousseApp(screen, sessions, showingPairing, { showingPairing = it })
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        outState.putBoolean("showingPairing", showingPairing)
        super.onSaveInstanceState(outState)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        receiveLink(intent)
    }

    override fun onDestroy() {
        pairing?.close()
        super.onDestroy()
    }

    private fun receiveLink(intent: Intent) {
        val link = intent.data ?: return
        if (intent.action == Intent.ACTION_VIEW && link.scheme == "mousse" && link.host == "pair") {
            intent.data = null
            showingPairing = true
            pairing?.preview(link.toString(), InvitationArrival.LINK_OR_PASTE)
        }
    }
}

@Composable
internal fun MousseApp(
    pairing: PairingScreenState?,
    sessions: MobileSessions?,
    showingPairing: Boolean,
    setShowingPairing: (Boolean) -> Unit,
    start: ListsStart = ListsStart(),
) {
    MousseTheme {
        val sheets = remember { SheetHost() }
        CompositionLocalProvider(LocalSheetHost provides sheets) {
            Box(Modifier.fillMaxSize().background(Mousse.colors.canvas)) {
                when {
                    pairing == null || sessions == null ->
                        StateView(MousseIcons.alert, "Couldn’t open pairing on this device.", tone = Tone.Danger)
                    showingPairing -> {
                        BackHandler { setShowingPairing(false) }
                        PairingScreen(pairing, onDone = { setShowingPairing(false) })
                    }
                    else -> ComputerListsScreen(sessions, pair = { setShowingPairing(true) }, start = start)
                }
                SheetLayer(sheets)
            }
        }
    }
}
