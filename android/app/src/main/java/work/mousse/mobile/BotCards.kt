package work.mousse.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.MobileActionFailure
import uniffi.mousse_mobile_core.MobileBotCard

/**
 * A bot's ask, question or held action, on the same lit card as a thread's questions. Every choice is the same
 * neutral button in the order the bot sent them: nothing is pre-selected or styled as the one to pick. The core sends
 * an answer at most once.
 */
@Composable
internal fun BotCard(card: MobileBotCard, answer: suspend (String) -> MobileActionFailure?) {
    val scope = rememberCoroutineScope()
    var busy by remember(card.id) { mutableStateOf(false) }
    var failure by remember(card.id) { mutableStateOf<String?>(null) }
    val c = Mousse.colors
    Column(
        Modifier.fillMaxWidth().padding(vertical = 4.dp).litCard().padding(MousseTokens.space4),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (card.title.isNotEmpty()) SelectionContainer { Text(card.title, style = Mousse.type.bodyStrong, color = c.text) }
        for (line in card.lines) Text(line, style = Mousse.type.callout, color = c.textSecondary)
        card.content?.let { content ->
            SelectionContainer {
                Text(
                    content, style = Mousse.type.codeSmall, color = c.text, softWrap = false,
                    modifier = Modifier.fillMaxWidth().clip(MousseShapes.code).background(c.sunken)
                        .horizontalScroll(rememberScrollState()).padding(12.dp)
                        .semantics { contentDescription = "Everything it will send" },
                )
            }
        }
        card.settled?.let { Text(it, style = Mousse.type.footnote, color = c.textSecondary) }
        card.blocked?.let { Text(it, style = Mousse.type.footnote, color = c.textSecondary) }
        if (card.choices.isNotEmpty()) Column(verticalArrangement = Arrangement.spacedBy(MousseTokens.space2)) {
            for (choice in card.choices) {
                val enabled = !busy && choice.unavailable == null
                Column(
                    Modifier.fillMaxWidth().heightIn(min = MousseTokens.touch).clip(MousseShapes.control).background(c.pressed)
                        .clickable(enabled = enabled, role = Role.Button) {
                            busy = true
                            failure = null
                            scope.launch {
                                try {
                                    failure = answer(choice.id)?.reason
                                } finally {
                                    busy = false
                                }
                            }
                        }
                        .alpha(if (enabled) 1f else 0.45f)
                        .padding(horizontal = 14.dp, vertical = 11.dp),
                ) {
                    Text(choice.label, style = Mousse.type.subhead, color = c.text)
                    choice.detail?.let { Text(it, style = Mousse.type.footnote, color = c.textSecondary) }
                }
                choice.unavailable?.let { Text(it, style = Mousse.type.footnote, color = c.textSecondary, modifier = Modifier.padding(start = 4.dp)) }
            }
        }
        if (card.other && card.choices.isNotEmpty()) {
            Text("Or answer in the chat.", style = Mousse.type.footnote, color = c.textMuted)
        }
        failure?.let { Text(it, style = Mousse.type.footnote, color = c.danger) }
    }
}
