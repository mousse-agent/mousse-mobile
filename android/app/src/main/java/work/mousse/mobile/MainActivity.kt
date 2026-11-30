package work.mousse.mobile

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import java.io.File
import uniffi.mousse_mobile_core.IdentityException
import uniffi.mousse_mobile_core.engineProtocol

class MainActivity : ComponentActivity() {
    private val identity by lazy { runCatching { openMobileIdentity(this) } }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val protocolVersion = engineProtocol()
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
        setContent {
            MaterialTheme(colorScheme = darkColorScheme(background = Color(0xFF1B1C23))) {
                Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    Column(
                        modifier = Modifier.safeDrawingPadding().padding(24.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterVertically),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        Text(
                            "Mousse",
                            modifier = Modifier.semantics { heading() },
                            color = Color(0xFFC5A7D9),
                            style = MaterialTheme.typography.headlineLarge,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            "engine protocol $protocolVersion",
                            color = Color.White.copy(alpha = 0.68f),
                            style = MaterialTheme.typography.bodyMedium,
                            textAlign = TextAlign.Center,
                        )
                        if (activeIdentity == null) {
                            Text("Couldn’t open this device’s key", color = Color.White)
                        }
                    }
                }
            }
        }
    }
}
