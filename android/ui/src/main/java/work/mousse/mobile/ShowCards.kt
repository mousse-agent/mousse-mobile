package work.mousse.mobile

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp

/*
 * The cards a bot shows with a message (desktop's BotCards.tsx): drawn from their words and numbers only, never from
 * HTML, style or script. Each is a soft panel like desktop's `.bot-card`, with the phone's type and colours.
 */

/** Where a checklist item is. */
enum class ChecklistMark { Done, Doing, Todo, Skipped }

/** One checklist line. */
data class ChecklistRow(val text: String, val mark: ChecklistMark)

/** A card's soft panel and optional title; [content] goes under the title. */
@Composable
fun ShowCardPanel(
    title: String?,
    modifier: Modifier = Modifier,
    description: String? = title,
    content: @Composable ColumnScope.() -> Unit,
) {
    val c = Mousse.colors
    Column(
        modifier.fillMaxWidth().clip(MousseShapes.control).background(c.text.fade(0.05f))
            .padding(horizontal = MousseTokens.space3, vertical = 10.dp)
            .semantics { description?.let { contentDescription = it } },
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        title?.let { Text(it, style = Mousse.type.subhead.copy(fontWeight = FontWeight.SemiBold), color = c.text) }
        content()
    }
}

/**
 * A fact's value as desktop draws it (`CardValue`): its words, with only `code`, **bold** and links' words styled;
 * anything else stays as written.
 */
@Composable
fun cardValue(text: String): AnnotatedString {
    val c = Mousse.colors
    val code = SpanStyle(fontFamily = Mousse.type.mono, background = c.sunken)
    val pattern = Regex("""`([^`]+)`|\*\*([^*]+)\*\*|\[([^\]\n]+)\]\(([^)\s]+)\)""")
    return buildAnnotatedString {
        var at = 0
        for (match in pattern.findAll(text)) {
            append(text, at, match.range.first)
            val (codeText, bold, link) = Triple(match.groups[1], match.groups[2], match.groups[3])
            when {
                codeText != null -> withStyle(code) { append(codeText.value) }
                bold != null -> withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(bold.value) }
                link != null -> withStyle(SpanStyle(color = c.accentText, textDecoration = TextDecoration.Underline)) { append(link.value) }
            }
            at = match.range.last + 1
        }
        if (at < text.length) append(text, at, text.length)
    }
}

/** Facts or specs: each label in bold above its value, like a reply's list of bold keys. */
@Composable
fun FactsCard(title: String?, rows: List<Pair<String, String>>, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    ShowCardPanel(title, modifier, description = title ?: "Facts") {
        SelectionContainer {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                for ((label, value) in rows) {
                    Column {
                        Text(label, style = Mousse.type.footnote.copy(fontWeight = FontWeight.SemiBold), color = c.textSecondary)
                        Text(cardValue(value), style = Mousse.type.callout, color = c.text)
                    }
                }
            }
        }
    }
}

private fun ChecklistMark.label() = when (this) {
    ChecklistMark.Done -> "Done"
    ChecklistMark.Doing -> "In progress"
    ChecklistMark.Todo -> "To do"
    ChecklistMark.Skipped -> "Skipped"
}

/** desktop's circle marks: a ticked circle when done, a dashed one in progress, an empty one to do, a struck one skipped. */
@Composable
fun ChecklistMarkView(mark: ChecklistMark, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    val tint = when (mark) {
        ChecklistMark.Done -> c.accent
        ChecklistMark.Doing -> c.text
        else -> c.textSecondary
    }
    Canvas(modifier.size(15.dp)) {
        val stroke = 1.5.dp.toPx()
        val radius = size.minDimension / 2 - stroke / 2
        val dashes = if (mark == ChecklistMark.Doing) PathEffect.dashPathEffect(floatArrayOf(2.5.dp.toPx(), 2.dp.toPx())) else null
        drawCircle(tint, radius, style = Stroke(stroke, pathEffect = dashes))
        val w = size.width
        when (mark) {
            ChecklistMark.Done -> {
                drawLine(tint, Offset(w * 0.32f, w * 0.52f), Offset(w * 0.45f, w * 0.65f), stroke)
                drawLine(tint, Offset(w * 0.45f, w * 0.65f), Offset(w * 0.69f, w * 0.38f), stroke)
            }
            ChecklistMark.Skipped -> drawLine(tint, Offset(w * 0.33f, w / 2), Offset(w * 0.67f, w / 2), stroke)
            else -> Unit
        }
    }
}

/** A checklist: each item with its mark; a skipped one struck through. */
@Composable
fun ChecklistCard(title: String?, rows: List<ChecklistRow>, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    ShowCardPanel(title, modifier, description = title ?: "Checklist") {
        Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
            for (row in rows) {
                Row(
                    Modifier.semantics(mergeDescendants = true) { contentDescription = "${row.mark.label()}: ${row.text}" },
                    horizontalArrangement = Arrangement.spacedBy(MousseTokens.space2),
                ) {
                    ChecklistMarkView(row.mark, Modifier.padding(top = 3.dp))
                    Text(
                        row.text,
                        style = Mousse.type.callout.copy(
                            textDecoration = if (row.mark == ChecklistMark.Skipped) TextDecoration.LineThrough else null,
                        ),
                        color = if (row.mark == ChecklistMark.Skipped) c.textSecondary else c.text,
                    )
                }
            }
        }
    }
}

/** A thin bar filled to [fraction] (0 to 1) in the accent colour. */
@Composable
fun MousseProgressBar(fraction: Float, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    val share = fraction.coerceIn(0f, 1f)
    Box(modifier.fillMaxWidth().height(6.dp).clip(MousseShapes.pill).background(c.text.fade(0.10f))) {
        if (share > 0f) Box(Modifier.fillMaxWidth(share).fillMaxHeight().clip(MousseShapes.pill).background(c.accent))
    }
}

/** Progress: its label and "done of total", the bar, and a note. */
@Composable
fun ProgressCard(label: String, done: Long, total: Long, note: String?, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    ShowCardPanel(null, modifier, description = null) {
        Row(verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(MousseTokens.space3)) {
            Text(label, style = Mousse.type.callout, color = c.text, modifier = Modifier.weight(1f))
            Text("$done of $total", style = Mousse.type.callout, color = c.textSecondary)
        }
        MousseProgressBar(
            if (total > 0) done.toFloat() / total else 0f,
            Modifier.padding(vertical = 2.dp).semantics {
                contentDescription = label
                progressBarRangeInfo = ProgressBarRangeInfo(done.toFloat(), 0f..total.toFloat().coerceAtLeast(1f))
            },
        )
        note?.let { Text(it, style = Mousse.type.footnote, color = c.textSecondary) }
    }
}

/** A card Mousse made (an automation, a watcher, an offer, a sandbox): its icon, title, lines and where to act on it. */
@Composable
fun NoticeCard(icon: MousseIcon, title: String, lines: List<String>, footnote: String?, modifier: Modifier = Modifier) {
    val c = Mousse.colors
    ShowCardPanel(null, modifier, description = null) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(MousseTokens.space2)) {
            Icon(icon, c.textSecondary, size = 16.dp)
            Text(title, style = Mousse.type.subhead.copy(fontWeight = FontWeight.SemiBold), color = c.text, modifier = Modifier.weight(1f))
        }
        for (line in lines) Text(line, style = Mousse.type.callout, color = c.textSecondary)
        footnote?.let { Text(it, style = Mousse.type.footnote, color = c.textMuted) }
    }
}
