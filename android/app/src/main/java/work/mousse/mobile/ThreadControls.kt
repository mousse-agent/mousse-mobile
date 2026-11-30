package work.mousse.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.MobileActionFailure
import uniffi.mousse_mobile_core.MobileConversation
import uniffi.mousse_mobile_core.MobileRequest
import uniffi.mousse_mobile_core.MobileThreadActions

/** The thread's open questions and approvals, as cards above the composer. */
@Composable
internal fun ThreadRequests(controls: MobileThreadActions, state: MobileConversation) {
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var failure by remember { mutableStateOf<String?>(null) }
    fun perform(action: suspend () -> MobileActionFailure?) {
        if (busy) return
        busy = true
        failure = null
        scope.launch {
            try {
                failure = action()?.reason
            } finally {
                busy = false
            }
        }
    }
    Column(Modifier.padding(horizontal = MousseTokens.space4), verticalArrangement = Arrangement.spacedBy(MousseTokens.space3)) {
        failure?.let { Text(it, style = Mousse.type.footnote, color = Mousse.colors.danger) }
        for (request in state.requests) key(request.id) {
            ThreadRequestCard(request, busy) { answer -> perform { controls.answer(request.id, answer) } }
        }
    }
}

/**
 * Desktop's question card. An approval shows exactly what it allows, and its choices are equal, neutral buttons in the
 * order the computer sent them, none chosen in advance.
 */
@Composable
private fun ThreadRequestCard(request: MobileRequest, busy: Boolean, submit: (Map<String, List<String>>) -> Unit) {
    val c = Mousse.colors
    var selected by remember { mutableStateOf(emptyMap<String, List<String>>()) }
    var custom by remember { mutableStateOf(emptyMap<String, String>()) }
    val answers = request.questions.associate { question ->
        val choices = selected[question.id].orEmpty()
        val text = custom[question.id].orEmpty().trim()
        question.id to when {
            text.isEmpty() -> choices
            question.multiple -> choices + text
            else -> listOf(text)
        }
    }
    val tone = if (request.approval) Tone.Warning else Tone.NeedsYou
    Column(
        Modifier.fillMaxWidth().litCard().padding(MousseTokens.space4),
        verticalArrangement = Arrangement.spacedBy(MousseTokens.space3),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(if (request.approval) MousseIcons.shield else MousseIcons.question, tone.color(), size = 18.dp)
            Spacer(Modifier.width(8.dp))
            Text(if (request.approval) "Approval requested" else "Question", style = Mousse.type.subhead, color = tone.color())
        }
        for (question in request.questions) {
            val lines = question.prompt.trim().lines()
            SelectionContainer {
                Column(verticalArrangement = Arrangement.spacedBy(MousseTokens.space2)) {
                    Text(lines.first(), style = Mousse.type.bodyStrong, color = c.text)
                    val rest = lines.drop(1).joinToString("\n").trim()
                    if (rest.isNotEmpty()) {
                        if (request.approval) {
                            Text(rest, style = Mousse.type.code, color = c.text,
                                modifier = Modifier.fillMaxWidth().clip(MousseShapes.code).background(c.sunken).padding(12.dp))
                        } else {
                            Text(rest, style = Mousse.type.callout, color = c.textSecondary)
                        }
                    }
                }
            }
            val single = request.approval && request.questions.size == 1
            if (single) {
                Row(horizontalArrangement = Arrangement.spacedBy(MousseTokens.space2)) {
                    for (option in question.options) {
                        MousseButton(option.label, { submit(mapOf(question.id to listOf(option.id))) },
                            Modifier.weight(1f), kind = ButtonKind.Neutral, enabled = !busy)
                    }
                }
            } else {
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    for (option in question.options) {
                        val options = selected[question.id].orEmpty()
                        val chosen = option.id in options
                        OptionRow(option.label, chosen, question.multiple, enabled = !busy) {
                            selected = selected + (question.id to when {
                                !question.multiple -> listOf(option.id)
                                chosen -> options - option.id
                                else -> options + option.id
                            })
                            if (!question.multiple) custom = custom - question.id
                        }
                    }
                }
            }
            if (!request.approval) {
                MousseTextField(custom[question.id].orEmpty(), { custom = custom + (question.id to it) },
                    label = "Or reply in your own words", enabled = !busy, singleLine = false)
            }
        }
        for (note in request.notes) Text(note, style = Mousse.type.footnote, color = c.textSecondary)
        if (!request.approval || request.questions.size > 1) {
            MousseButton("Submit answers", { submit(answers) }, Modifier.fillMaxWidth(), kind = ButtonKind.Primary,
                enabled = !busy && answers.values.none { it.isEmpty() })
        }
    }
}

/** A choice row with desktop's 16dp radio or checkbox; selection is a filled row, never pre-set. */
@Composable
private fun OptionRow(label: String, chosen: Boolean, multiple: Boolean, enabled: Boolean, toggle: () -> Unit) {
    val c = Mousse.colors
    Row(
        Modifier.fillMaxWidth().heightIn(min = MousseTokens.touch)
            .then(if (chosen) Modifier.selectedBand(MousseShapes.control) else Modifier)
            .clip(MousseShapes.control)
            .clickable(enabled = enabled, role = if (multiple) Role.Checkbox else Role.RadioButton, onClick = toggle)
            .semantics { this.selected = chosen }
            .padding(horizontal = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val shape = if (multiple) RoundedCornerShape(4.dp) else CircleShape
        Box(
            Modifier.size(18.dp).clip(shape)
                .background(if (chosen) c.accentDeep else androidx.compose.ui.graphics.Color.Transparent)
                .border(1.5.dp, if (chosen) c.accentDeep else c.textSecondary.fade(0.6f), shape),
            contentAlignment = Alignment.Center,
        ) {
            if (chosen) {
                if (multiple) Icon(MousseIcons.check, androidx.compose.ui.graphics.Color.White, size = 13.dp, weight = 2.6f)
                else Box(Modifier.size(7.dp).clip(CircleShape).background(androidx.compose.ui.graphics.Color.White))
            }
        }
        Spacer(Modifier.width(12.dp))
        Text(label, style = Mousse.type.callout, color = c.text)
    }
}
