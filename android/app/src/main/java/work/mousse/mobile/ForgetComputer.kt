package work.mousse.mobile

import android.content.Context
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import uniffi.mousse_mobile_core.ComputerStatus
import uniffi.mousse_mobile_core.MobileSessions

/**
 * "Forget computer" with a confirmation. It deletes only this computer's pairing
 * and what the phone keeps for it. The phone's key stays for its other pairings.
 */
@Composable
internal fun ForgetComputerButton(sessions: MobileSessions, computer: ComputerStatus, done: () -> Unit) {
    val context = LocalContext.current
    var asking by remember(computer.identity) { mutableStateOf(false) }
    var failure by remember(computer.identity) { mutableStateOf<String?>(null) }
    TextButton(onClick = { asking = true }) {
        Text("Forget computer", color = MaterialTheme.colorScheme.error)
    }
    failure?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant) }
    if (asking) AlertDialog(
        onDismissRequest = { asking = false },
        title = { Text("Forget ${computer.name}?") },
        text = {
            Text("This phone deletes its pairing with ${computer.name} and what it keeps for it, including unsent messages. To use it again, pair again.")
        },
        confirmButton = {
            TextButton(onClick = {
                asking = false
                try {
                    sessions.forget(computer.identity)
                    context.getSharedPreferences("composer-models", Context.MODE_PRIVATE)
                        .edit().remove(computer.identity).apply()
                    synchronized(pictureCache) {
                        pictureCache.snapshot().keys.filter { computer.identity in it }.forEach { pictureCache.remove(it) }
                    }
                    done()
                } catch (_: Exception) {
                    failure = "Couldn’t forget this computer."
                }
            }) { Text("Forget", color = MaterialTheme.colorScheme.error) }
        },
        dismissButton = { TextButton(onClick = { asking = false }) { Text("Cancel") } },
    )
}
