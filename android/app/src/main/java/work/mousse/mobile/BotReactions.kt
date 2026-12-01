package work.mousse.mobile

import android.content.Context
import android.widget.Toast
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import uniffi.mousse_mobile_core.MobileActionFailure
import uniffi.mousse_mobile_core.MobileBotMessage
import uniffi.mousse_mobile_core.MobileBots
import uniffi.mousse_mobile_core.botQuickReactions
import uniffi.mousse_mobile_core.botReactionEmoji
import uniffi.mousse_mobile_core.reactionToggled

/**
 * The owner's reactions in a bot chat (desktop's `bots.chat.react`): one emoji per bot message. The core shows a new
 * one at once, dimmed until the computer has it, and keeps it on the phone while the computer can't be reached.
 */
internal class BotReactions(private val reader: () -> MobileBots?, private val context: Context) {
    /** Sets [emoji] on [message], or takes its reaction off with null; says why when that can't be done. */
    suspend fun react(message: MobileBotMessage, emoji: String?) {
        val bots = reader() ?: return
        bots.react(message.id, emoji)?.let { say(it) }
    }

    fun say(failure: MobileActionFailure) {
        Toast.makeText(context, failure.reason, Toast.LENGTH_SHORT).show()
    }
}

@Composable
internal fun rememberBotReactions(reader: MobileBots?): BotReactions {
    val context = LocalContext.current
    val current = androidx.compose.runtime.rememberUpdatedState(reader)
    return remember(context) { BotReactions({ current.value }, context) }
}

/** A refusal of a reaction sent while no one waited for it (after the chat came back), said once. */
@Composable
internal fun ReactionRefusals(failure: MobileActionFailure?, reactions: BotReactions) {
    LaunchedEffect(failure) { failure?.let(reactions::say) }
}

/**
 * The quick reactions floating just above a selected bot message, the owner's own lit; "+" widens them to desktop's
 * grid of every bot emoji. A pick sets it, or takes it off when it is the one already there.
 */
@Composable
internal fun ReactionPopup(current: String?, onPick: (String?) -> Unit) {
    var all by remember { mutableStateOf(false) }
    val density = LocalDensity.current
    val position = remember(density) { AboveMessage(with(density) { 16.dp.roundToPx() }, with(density) { 6.dp.roundToPx() }, with(density) { 112.dp.roundToPx() }) }
    val mine = setOfNotNull(current)
    val pick: (String) -> Unit = { emoji -> onPick(reactionToggled(current, emoji)) }
    Popup(popupPositionProvider = position, properties = PopupProperties(focusable = false, dismissOnBackPress = false, dismissOnClickOutside = false)) {
        if (all) ReactionGrid(botReactionEmoji(), pick, Modifier.padding(2.dp), mine = mine)
        else QuickReactions(botQuickReactions(), pick, Modifier.padding(2.dp), mine = mine, onMore = { all = true })
    }
}

/** Above the message, from its start; under the screen's bar over a tall message whose top has scrolled away. */
private class AboveMessage(private val side: Int, private val gap: Int, private val top: Int) : PopupPositionProvider {
    override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
        val x = (anchorBounds.left + side).coerceAtMost(windowSize.width - popupContentSize.width - side).coerceAtLeast(0)
        val above = anchorBounds.top - popupContentSize.height - gap
        val y = if (above >= top) above else maxOf(anchorBounds.top + gap, top)
        return IntOffset(x, y)
    }
}

/** The owner's reaction under a bot message: one chip, dimmed while it is on its way; a tap takes it off. */
@Composable
internal fun BotReactionChip(message: MobileBotMessage, enabled: Boolean, onRemove: () -> Unit) {
    val emoji = message.reaction ?: return
    ReactionChips(listOf(ReactionChipItem(emoji, 1, mine = true, pending = message.reactionPending)), { onRemove() }, enabled = enabled)
}
