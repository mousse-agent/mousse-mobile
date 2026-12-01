package work.mousse.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import uniffi.mousse_mobile_core.MobileNotice
import uniffi.mousse_mobile_core.MobileNoticeTone
import uniffi.mousse_mobile_core.MobileSender

/** A notice from Mousse the core read off a thread row (`notice.rs`), as the UI library's quiet [SystemRow]. */
@Composable
internal fun NoticeRow(notice: MobileNotice) {
    SystemRow(
        notice.lines.map { line ->
            SystemLine(noticeIcon(line.icon), line.name, line.detail, line.tone.system(), line.words.map { SystemWords(it.text, it.mono) })
        },
        more = notice.more.toInt(),
        modifier = Modifier.padding(vertical = 4.dp),
    )
}

/**
 * The bubble of a message sent in a thread: the person's own, or, when another agent or a bot wrote it, a neutral one
 * that names its sender, as desktop does.
 */
@Composable
internal fun SentBubble(sender: MobileSender?, content: @Composable () -> Unit) {
    val c = Mousse.colors
    Column(Modifier.clip(MousseShapes.bubble).background(if (sender == null) c.bubble else c.text.fade(0.06f))
        .padding(horizontal = 14.dp, vertical = 10.dp)) {
        if (sender != null) SenderLabel(sender.name, sender.thread)
        content()
    }
}

internal fun noticeIcon(key: String): MousseIcon = when (key) {
    "terminal" -> MousseIcons.terminal
    "agent" -> MousseIcons.sparkle
    "note" -> MousseIcons.chat
    "wake" -> MousseIcons.recent
    "thread" -> MousseIcons.link
    "question" -> MousseIcons.question
    else -> MousseIcons.info
}

private fun MobileNoticeTone.system(): SystemTone = when (this) {
    MobileNoticeTone.DONE -> SystemTone.Done
    MobileNoticeTone.FAILED -> SystemTone.Failed
    MobileNoticeTone.STOPPED -> SystemTone.Stopped
    MobileNoticeTone.ASKING -> SystemTone.Asking
    MobileNoticeTone.WAITING -> SystemTone.Waiting
}
