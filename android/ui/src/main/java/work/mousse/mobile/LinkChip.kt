package work.mousse.mobile

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * What a link chip shows: an icon for the kind of place, the link's words (or the place's own name), and how that
 * place stands now, as desktop's thread chip does. A quiet chip is a place the phone can't open; it still answers a tap.
 */
@Immutable
data class LinkChipLook(
    val icon: MousseIcon,
    val label: String,
    val status: String? = null,
    val tone: Tone = Tone.Neutral,
    val quiet: Boolean = false,
)

object LinkChipDefaults {
    /** Longest chip in a line of text; a longer title ends in an ellipsis. */
    val maxWidth: Dp = 240.dp
    internal val icon = 14.dp
    internal val start = 7.dp
    internal val end = 9.dp
    internal val gap = 5.dp
    internal val statusGap = 7.dp
    internal val dot = 6.dp
}

/**
 * A link inside text, drawn as a chip: one tap opens it, a long press offers [LinkActionsSheet]. It fills the height
 * its line gives it, so the line itself is the tap target; [rememberLinkChipWidth] says how wide to make that place.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun LinkChip(
    look: LinkChipLook,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    modifier: Modifier = Modifier,
    onClickLabel: String = "Open",
) {
    val c = Mousse.colors
    val ink = if (look.quiet) c.textSecondary else c.accentText
    val description = listOfNotNull(look.label, look.status).joinToString(", ")
    Row(
        modifier.widthIn(max = LinkChipDefaults.maxWidth).fillMaxHeight().padding(vertical = 1.dp)
            .clip(MousseShapes.small)
            .background(if (look.quiet) c.pressed else c.accentTint)
            .combinedClickable(role = Role.Button, onClickLabel = onClickLabel, onLongClickLabel = "Link actions",
                onLongClick = onLongClick, onClick = onClick)
            .semantics { contentDescription = description }
            .padding(start = LinkChipDefaults.start, end = LinkChipDefaults.end),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(look.icon, ink, size = LinkChipDefaults.icon)
        Spacer(Modifier.width(LinkChipDefaults.gap))
        Text(look.label, style = Mousse.type.subhead, color = ink, maxLines = 1, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f, fill = false))
        look.status?.let { status ->
            val mark = look.tone.color()
            Spacer(Modifier.width(LinkChipDefaults.statusGap))
            Box(Modifier.size(LinkChipDefaults.dot).clip(CircleShape).background(mark))
            Spacer(Modifier.width(4.dp))
            Text(status, style = Mousse.type.caption, color = mark, maxLines = 1)
        }
    }
}

/** How wide a [LinkChip] with a given look is, up to [LinkChipDefaults.maxWidth], for text that keeps a place for it. */
@Composable
fun rememberLinkChipWidth(): (LinkChipLook) -> Dp {
    val measurer = rememberTextMeasurer(cacheSize = 32)
    val density = LocalDensity.current
    val label = Mousse.type.subhead
    val caption = Mousse.type.caption
    return remember(measurer, density, label, caption) {
        { look ->
            with(density) {
                val words = measurer.measure(look.label, label, maxLines = 1).size.width.toDp()
                val status = look.status?.let {
                    LinkChipDefaults.statusGap + LinkChipDefaults.dot + 4.dp +
                        measurer.measure(it, caption, maxLines = 1).size.width.toDp()
                } ?: 0.dp
                val whole = LinkChipDefaults.start + LinkChipDefaults.icon + LinkChipDefaults.gap + words + status +
                    LinkChipDefaults.end + 2.dp
                minOf(whole, LinkChipDefaults.maxWidth)
            }
        }
    }
}

/**
 * What a long press on a link offers: open it (when the phone can), copy its address, or share it. [title] names the
 * place; [href] is shown so the person sees exactly what is copied.
 */
@Composable
fun LinkActionsSheet(title: String, href: String, onDismiss: () -> Unit, onOpen: (() -> Unit)?) {
    val context = LocalContext.current
    MousseSheet(title, onDismiss, subtitle = href) {
        if (onOpen != null) {
            ListRow("Open", leading = { Icon(MousseIcons.chat, Mousse.colors.text) }, onClick = {
                onDismiss()
                onOpen()
            })
        }
        ListRow("Copy link", leading = { Icon(MousseIcons.copy, Mousse.colors.text) }, onClick = {
            val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            clipboard.setPrimaryClip(ClipData.newPlainText("Link", href))
            onDismiss()
        })
        ListRow("Share", leading = { Icon(MousseIcons.send, Mousse.colors.text) }, onClick = {
            val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, href)
            context.startActivity(Intent.createChooser(send, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            onDismiss()
        })
    }
}
