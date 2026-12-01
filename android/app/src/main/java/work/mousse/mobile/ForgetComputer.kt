package work.mousse.mobile

import android.content.Context
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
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
    Column(Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4)) {
        GroupCard {
            ListRow("Forget computer", leading = { IconTile(MousseIcons.trash, Mousse.colors.danger) }, onClick = { asking = true },
                titleColor = Mousse.colors.danger)
        }
        failure?.let { SheetNote(it, tone = Tone.Danger) }
    }
    if (asking) MousseSheet(
        "Forget ${computer.name}?",
        onDismiss = { asking = false },
        subtitle = "This phone deletes its pairing with ${computer.name} and what it keeps for it, including unsent messages. To use it again, pair again.",
    ) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space5, vertical = MousseTokens.space2),
            horizontalArrangement = Arrangement.spacedBy(MousseTokens.space2),
        ) {
            MousseButton("Cancel", { asking = false }, Modifier.weight(1f))
            MousseButton("Forget", {
                asking = false
                try {
                    sessions.forget(computer.identity)
                    context.getSharedPreferences("composer-models", Context.MODE_PRIVATE)
                        .edit().remove(computer.identity).apply()
                    synchronized(pictureCache) {
                        pictureCache.snapshot().keys.filter { computer.identity in it }.forEach { pictureCache.remove(it) }
                    }
                    // The kept copies are named by a hash, so all go: they are only a cache.
                    uniffi.mousse_mobile_core.mediaCacheClear()
                    done()
                } catch (_: Exception) {
                    failure = "Couldn’t forget this computer."
                }
            }, Modifier.weight(1f), kind = ButtonKind.Danger)
        }
    }
}
