package work.mousse.mobile

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import uniffi.mousse_mobile_core.MobileChecklistState
import uniffi.mousse_mobile_core.MobileNoticeKind
import uniffi.mousse_mobile_core.MobileShowCard

/**
 * A message's cards (a bot's `show_card`, and Mousse's own), drawn natively from their data in order. A revised card
 * arrives as the same message again, so these redraw from the newest copy.
 */
@Composable
internal fun MessageCards(cards: List<MobileShowCard>, pictures: MediaReader?, message: String, modifier: Modifier = Modifier) {
    if (cards.isEmpty()) return
    Column(modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (card in cards) ShowCardView(card, pictures, message)
    }
}

@Composable
private fun ShowCardView(card: MobileShowCard, pictures: MediaReader?, message: String) {
    when (card) {
        is MobileShowCard.Facts -> FactsCard(card.title, card.rows.map { it.label to it.value })
        is MobileShowCard.Checklist -> ChecklistCard(card.title, card.items.map { ChecklistRow(it.text, it.state.mark()) })
        is MobileShowCard.Progress -> ProgressCard(card.label, card.done.toLong(), card.total.toLong(), card.note)
        is MobileShowCard.Gallery -> ShowCardPanel(card.title, description = card.title ?: "Pictures") {
            pictures?.let { MessageMedia(card.pictures, it, message) }
        }
        is MobileShowCard.Notice -> NoticeCard(card.kind.icon(), card.title, card.lines, card.footnote)
    }
}

private fun MobileChecklistState.mark() = when (this) {
    MobileChecklistState.DONE -> ChecklistMark.Done
    MobileChecklistState.DOING -> ChecklistMark.Doing
    MobileChecklistState.TODO -> ChecklistMark.Todo
    MobileChecklistState.SKIPPED -> ChecklistMark.Skipped
}

private fun MobileNoticeKind.icon() = when (this) {
    MobileNoticeKind.AUTOMATION -> MousseIcons.recent
    MobileNoticeKind.WATCHER -> MousseIcons.waiting
    MobileNoticeKind.OFFER -> MousseIcons.send
    MobileNoticeKind.SANDBOX -> MousseIcons.shield
}
