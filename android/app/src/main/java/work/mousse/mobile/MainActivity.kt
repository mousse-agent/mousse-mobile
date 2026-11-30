package work.mousse.mobile

import android.content.Intent
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import java.io.File
import uniffi.mousse_mobile_core.IdentityException
import uniffi.mousse_mobile_core.InvitationArrival
import uniffi.mousse_mobile_core.MobilePairing
import uniffi.mousse_mobile_core.MobileSessions

class MainActivity : ComponentActivity() {
    private val identity by lazy { runCatching { openMobileIdentity(this) } }
    private var pairing: PairingScreenState? = null
    private var showingPairing by mutableStateOf(false)
    private val scanner = registerForActivityResult(ScanContract()) { result ->
        result.contents?.let { pairing?.preview(it, InvitationArrival.IN_APP_SCAN) }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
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
            MaterialTheme(colorScheme = darkColorScheme(
                background = Color(0xFF1B1C23),
                primary = Color(0xFFC5A7D9),
            )) {
                Surface(modifier = Modifier.fillMaxSize()) {
                    when {
                        screen == null || sessions == null -> Text("Couldn’t open pairing on this device.")
                        showingPairing -> {
                            BackHandler { showingPairing = false }
                            PairingScreen(screen, ::scan, onDone = { showingPairing = false })
                        }
                        else -> ComputerListsScreen(sessions, pair = { showingPairing = true })
                    }
                }
            }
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

    private fun scan() {
        scanner.launch(ScanOptions().apply {
            setDesiredBarcodeFormats(ScanOptions.QR_CODE)
            setPrompt("Scan the QR code shown on the other computer.")
            setBeepEnabled(false)
            setBarcodeImageEnabled(false)
        })
    }
}
