package work.mousse.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/**
 * Debug-only: the whole icon catalogue on demo route `icons` (docs/agent-ui-loop.md): every line icon and provider
 * mark with its name, in the theme the route asks for, and how desktop's provider ids map onto the marks.
 * `icons/marks` and `icons/lines` show one half each, so each fits a screenshot or two.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun IconCatalogue(part: String? = null) {
    val c = Mousse.colors
    val marks = MousseMarks.all
    val showMarks = part != "lines"
    val showLines = part == null || part == "lines"
    Screen {
        HomeTitleBar("Icons")
        LazyColumn(Modifier.fillMaxSize(), contentPadding = listPadding()) {
            if (showMarks) item(key = "marks-label") { SectionLabel("Provider marks · ${marks.size} + generic", icon = MousseIcons.provider) }
            if (showMarks) item(key = "marks") { Cells(marks + MousseIcons.provider, size = 28) }
            if (part == null || part == "marks") item(key = "sizes-label") { SectionLabel("Marks at 14, 16 and 20") }
            if (part == null || part == "marks") item(key = "sizes") {
                FlowRow(
                    Modifier.padding(horizontal = MousseTokens.space4),
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    for (icon in listOf(MousseMarks.claude, MousseMarks.openai, MousseMarks.google, MousseMarks.copilot, MousseMarks.antigravity, MousseMarks.meta)) {
                        Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                            for (size in listOf(14, 16, 20)) Icon(icon, c.text, size = size.dp)
                        }
                    }
                }
            }
            if (part == null || part == "marks") item(key = "ids-label") { SectionLabel("Provider ids") }
            if (part == null || part == "marks") item(key = "ids") {
                Column(Modifier.padding(horizontal = MousseTokens.space4), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    for (id in listOf("claude:work", "codex", "pi:openrouter", "acp:gemini", "acp:my-agent", "pi:local-ollama")) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(providerIcon(id), c.text, size = 18.dp)
                            Spacer(Modifier.width(8.dp))
                            Text("$id → ${providerKey(id)}", style = Mousse.type.footnote, color = c.textSecondary)
                        }
                    }
                }
            }
            if (showLines) item(key = "line-label") { SectionLabel("Line icons · ${MousseIcons.all.size}") }
            if (showLines) item(key = "line") { Cells(MousseIcons.all, size = 24) }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Cells(icons: List<MousseIcon>, size: Int) {
    val c = Mousse.colors
    FlowRow(
        Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space3),
        horizontalArrangement = Arrangement.Start,
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        for (icon in icons) {
            Column(
                Modifier.width(76.dp).semantics { contentDescription = icon.name },
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Box(Modifier.size(40.dp).clip(MousseShapes.control).background(c.raised), contentAlignment = Alignment.Center) {
                    Icon(icon, c.text, size = size.dp)
                }
                Text(icon.name, style = Mousse.type.caption, color = c.textMuted, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    textAlign = TextAlign.Center, modifier = Modifier.padding(top = 2.dp))
            }
        }
    }
}
