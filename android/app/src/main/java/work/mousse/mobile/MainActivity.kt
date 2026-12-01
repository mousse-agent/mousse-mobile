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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.Modifier
import java.io.File
import uniffi.mousse_mobile_core.IdentityException
import uniffi.mousse_mobile_core.InvitationArrival
import uniffi.mousse_mobile_core.MobilePairing
import uniffi.mousse_mobile_core.MobileLinkKind
import uniffi.mousse_mobile_core.MobileSessions
import uniffi.mousse_mobile_core.parseMousseLink

class MainActivity : ComponentActivity() {
    private val identity by lazy { runCatching { openMobileIdentity(this) } }
    private var pairing: PairingScreenState? = null
    private var sessions: MobileSessions? = null
    private val lanBrowser by lazy { LanBrowser(this) }
    private var showingPairing by mutableStateOf(false)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Speed.processStarted()
        // Copies of pictures and files from the computers, bounded by the core (count and size).
        uniffi.mousse_mobile_core.mediaCacheOpen(java.io.File(cacheDir, "media").path)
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
        sessions?.let {
            runCatching { it.setLocalNetworkBrowser(lanBrowser) }
            lifecycle.addObserver(SessionSignals(this, it))
        }
        this.sessions = sessions
        testLan(intent)
        showingPairing = savedInstanceState?.getBoolean("showingPairing") == true
        pairing = screen
        // A link is used once: Android hands the first intent back when the app is recreated or opened from Recents.
        val replayed = savedInstanceState != null || intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
        if (!replayed) receiveLink(intent)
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
        testLan(intent)
    }

    /** Debug builds only: `--es test-lan host:port` stands in for what a browse finds (the emulator hides multicast). */
    private fun testLan(intent: Intent) {
        if (!BuildConfig.DEBUG) return
        val addresses = intent.getStringExtra("test-lan") ?: return
        lanBrowser.testAddresses = addresses.split(',').map { it.trim() }.filter { it.isNotEmpty() }
        sessions?.lookForDirect()
    }

    override fun onDestroy() {
        pairing?.close()
        super.onDestroy()
    }

    /**
     * A `mousse://` link opened from outside the app (a browser, notes, another chat), also from a cold start. A pairing
     * link opens pairing, which asks before anything is joined. A thread or bot link waits in [LinkInbox] until the home
     * is up, then opens there; anything the core doesn't read as a Mousse address is dropped. A link only navigates.
     */
    private fun receiveLink(intent: Intent) {
        val data = intent.data ?: return
        if (intent.action != Intent.ACTION_VIEW || !data.scheme.equals("mousse", ignoreCase = true)) return
        intent.data = null
        val link = parseMousseLink(data.toString()) ?: return
        when (link.kind) {
            MobileLinkKind.PAIR -> {
                showingPairing = true
                pairing?.preview(link.href, InvitationArrival.LINK_OR_PASTE)
            }
            else -> {
                if (pairing?.busy != true) showingPairing = false
                LinkInbox.post(link)
            }
        }
    }
}

@Composable
internal fun MousseApp(
    pairing: PairingScreenState?,
    sessions: MobileSessions?,
    showingPairing: Boolean,
    setShowingPairing: (Boolean) -> Unit,
    start: HomeStart = HomeStart(),
) {
    MousseTheme {
        val sheets = remember { SheetHost() }
        // First run, with nothing paired, starts at pairing; after that the home is the start.
        var paired by remember(sessions) { mutableStateOf(sessions?.statuses()?.computers?.isNotEmpty() == true) }
        if (sessions != null) LaunchedEffect(sessions) {
            var statuses = sessions.statuses()
            while (true) {
                paired = statuses.computers.isNotEmpty()
                statuses = sessions.nextStatuses(statuses.revision)
            }
        }
        // The first pairing stays on screen until its person closes it, so "Paired with …" (or a session error) shows.
        var onboarding by rememberSaveable { mutableStateOf(!paired) }
        val pairingBusy = pairing?.busy == true
        val firstRun = !paired || (onboarding && pairingBusy)
        // The home outlives the screens over it: pairing another computer from Settings keeps every computer's
        // streams open, writes already sent finish, and closing pairing returns to where the person was.
        val core = LocalCoreObjects.current
        val home = remember(sessions) { sessions?.let { runCatching { core.home(it) }.getOrNull() } }
        DisposableEffect(home) { onDispose { home?.stop(); home?.destroy() } }
        val writes = rememberCoroutineScope()
        val homeState = rememberSaveableStateHolder()
        LaunchedEffect(paired, pairingBusy) {
            when {
                // Nothing paired (the last computer forgotten): the next pairing is a first one, and the home starts afresh.
                !paired -> {
                    onboarding = true
                    homeState.removeState("home")
                }
                // The first pairing closed, by Done or by Back: the home, not an idle pairing screen.
                onboarding && !pairingBusy -> {
                    onboarding = false
                    setShowingPairing(false)
                }
            }
        }
        CompositionLocalProvider(LocalSheetHost provides sheets) {
            Box(Modifier.fillMaxSize().background(Mousse.colors.canvas)) {
                when {
                    pairing == null || sessions == null ->
                        StateView(MousseIcons.alert, "Couldn’t open pairing on this device.", tone = Tone.Danger)
                    firstRun -> PairingScreen(pairing, onDone = { onboarding = false; setShowingPairing(false) }, closable = false)
                    showingPairing -> {
                        BackHandler { setShowingPairing(false) }
                        PairingScreen(pairing, onDone = { setShowingPairing(false) })
                    }
                    home == null -> StateView(MousseIcons.alert, "Couldn’t open the home.", tone = Tone.Danger)
                    else -> homeState.SaveableStateProvider("home") {
                        HomeScreen(sessions, home, writes, pair = { setShowingPairing(true) }, start = start, pairLink = { link ->
                            pairing.preview(link, InvitationArrival.LINK_OR_PASTE)
                            setShowingPairing(true)
                        })
                    }
                }
                SheetLayer(sheets)
            }
        }
    }
}
