package work.mousse.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.MobileActionFailure
import uniffi.mousse_mobile_core.MobileBotCard

/**
 * A bot's ask, question or held action. Every choice looks the same: nothing is
 * pre-selected or styled as the one to pick. The core sends an answer at most once.
 */
@Composable
internal fun BotCard(card: MobileBotCard, answer: suspend (String) -> MobileActionFailure?) {
    val scope = rememberCoroutineScope()
    var busy by remember(card.id) { mutableStateOf(false) }
    var failure by remember(card.id) { mutableStateOf<String?>(null) }
    val quiet = MaterialTheme.colorScheme.onSurfaceVariant
    Column(Modifier.fillMaxWidth().padding(vertical = MousseSpacing.small)
        .background(MaterialTheme.colorScheme.surfaceContainer, MousseSpacing.card)
        .padding(MousseSpacing.inset)) {
        if (card.title.isNotEmpty()) SelectionContainer { Text(card.title, fontWeight = FontWeight.SemiBold) }
        for (line in card.lines) Text(line, color = quiet)
        card.content?.let { content ->
            SelectionContainer {
                Text(content, Modifier.horizontalScroll(rememberScrollState())
                    .semantics { contentDescription = "Everything it will send" },
                    fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall)
            }
        }
        card.settled?.let { Text(it, color = quiet) }
        card.blocked?.let { Text(it, color = quiet) }
        for (choice in card.choices) {
            OutlinedButton(enabled = !busy && choice.unavailable == null, onClick = {
                busy = true
                failure = null
                scope.launch {
                    try {
                        failure = answer(choice.id)?.reason
                    } finally {
                        busy = false
                    }
                }
            }) {
                Column {
                    Text(choice.label)
                    choice.detail?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
                }
            }
            choice.unavailable?.let { Text(it, color = quiet, style = MaterialTheme.typography.bodySmall) }
        }
        if (card.other && card.choices.isNotEmpty()) {
            Text("Or answer in the chat.", color = quiet, style = MaterialTheme.typography.bodySmall)
        }
        failure?.let { Text(it, color = quiet) }
    }
}
