package work.mousse.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** How a notice line reads at a glance, as desktop's dot: done and stopped stay quiet. */
enum class SystemTone { Done, Failed, Stopped, Asking, Waiting }

/** A piece of what a notice line opens on: words, or output in a monospace block. */
data class SystemWords(val text: String, val mono: Boolean)

/** One line of a notice: who or what (`name`), what happened (`detail`), and what a tap opens. */
data class SystemLine(val icon: MousseIcon, val name: String, val detail: String, val tone: SystemTone, val words: List<SystemWords>)

/**
 * A notice from Mousse in a transcript (a background command ended, a subagent finished, a wake-up is due): never the
 * person's bubble. Quiet lines on the left, each an icon, a name and what happened; a line with more to read opens in
 * place on it, output in a monospace block. Desktop's notice rows.
 */
@Composable
fun SystemRow(lines: List<SystemLine>, more: Int = 0, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    Column(modifier.fillMaxWidth().padding(horizontal = MousseTokens.space4, vertical = 2.dp)) {
        lines.forEach { line -> SystemLineRow(line) }
        if (more > 0) {
            Text("and $more more", style = Mousse.type.callout, color = c.textMuted,
                modifier = Modifier.padding(start = 24.dp).heightIn(min = 32.dp).padding(vertical = 6.dp))
        }
    }
}

@Composable
private fun SystemLineRow(line: SystemLine) {
    val c = Mousse.colors
    var open by rememberSaveable(line.name, line.detail) { mutableStateOf(false) }
    val canOpen = line.words.isNotEmpty()
    val tint = toneColor(line.tone)
    Column {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 40.dp).clip(MousseShapes.small)
                .then(if (canOpen) Modifier.clickable(role = Role.Button, onClickLabel = if (open) "Hide" else "Show") { open = !open } else Modifier)
                .semantics(mergeDescendants = true) { contentDescription = "Notice from Mousse: ${line.name} ${line.detail}" },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(line.icon, tint, size = 14.dp)
            Spacer(Modifier.width(10.dp))
            Text(line.name, style = Mousse.type.callout, color = c.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false))
            if (line.detail.isNotEmpty()) {
                Spacer(Modifier.width(6.dp))
                Text(line.detail, style = Mousse.type.callout, color = if (line.tone == SystemTone.Failed) c.danger else c.textMuted,
                    maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
            }
            if (canOpen) {
                Spacer(Modifier.width(4.dp))
                Icon(MousseIcons.chevronRight, c.textMuted.fade(0.7f), size = 13.dp, modifier = Modifier.rotate(if (open) 90f else 0f))
            }
        }
        if (open && canOpen) {
            SelectionContainer {
                Column(Modifier.padding(start = 24.dp, bottom = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    line.words.forEach { part ->
                        if (part.mono) {
                            Text(part.text, style = Mousse.type.codeSmall, color = c.text,
                                modifier = Modifier.fillMaxWidth().clip(MousseShapes.code).background(c.sunken).padding(10.dp))
                        } else {
                            Text(part.text, style = Mousse.type.callout, color = c.textSecondary)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun toneColor(tone: SystemTone): Color {
    val c = Mousse.colors
    return when (tone) {
        SystemTone.Failed -> c.danger
        SystemTone.Asking -> c.warning
        else -> c.textMuted
    }
}

/**
 * Who wrote a message another agent or one of the owner's bots sent into a thread, over its bubble: "Agent · <its
 * thread>", or the bot's face and name. Desktop's sender header.
 */
@Composable
fun SenderLabel(name: String, thread: String? = null, face: (@Composable () -> Unit)? = null) {
    val c = Mousse.colors
    Row(Modifier.padding(bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        if (face != null) face() else Icon(MousseIcons.mouse, c.textSecondary, size = 13.dp)
        Spacer(Modifier.width(6.dp))
        Text(name, style = Mousse.type.footnote, color = c.textSecondary, maxLines = 1)
        if (!thread.isNullOrEmpty()) {
            Text(" · $thread", style = Mousse.type.footnote, color = c.textMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** Over a message the person sent into a turn that was already running: desktop's "Steer". */
@Composable
fun SteerLabel() {
    val c = Mousse.colors
    Row(Modifier.padding(bottom = 4.dp).semantics(mergeDescendants = true) { contentDescription = "Steer: sent into the reply while it ran" },
        verticalAlignment = Alignment.CenterVertically) {
        Icon(MousseIcons.steer, c.textMuted, size = 12.dp)
        Spacer(Modifier.width(4.dp))
        Text("Steer", style = Mousse.type.footnote, color = c.textMuted)
    }
}
