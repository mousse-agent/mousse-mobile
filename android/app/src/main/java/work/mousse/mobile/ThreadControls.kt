
package work.mousse.mobile

import androidx.compose.foundation.background

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.*

@Composable
internal fun ThreadControls(controls: MobileThreadActions, state: MobileConversation) {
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
    Column(Modifier.padding(horizontal = 16.dp)) {
        failure?.let { Text(it) }
        state.runId?.takeIf { state.working }?.let { run ->
            TextButton(enabled = !busy, onClick = { perform { controls.stopTurn(run) } }) { Text("Stop") }

        }
        for (request in state.requests) key(request.id) {
            ThreadRequestCard(request, busy) { answer -> perform { controls.answer(request.id, answer) } }
        }
    }
}

@Composable
private fun ThreadRequestCard(request: MobileRequest, busy: Boolean, submit: (Map<String, List<String>>) -> Unit) {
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
    Column(Modifier.fillMaxWidth().padding(vertical = MousseSpacing.small)
        .background(MaterialTheme.colorScheme.surfaceContainer, MousseSpacing.card)
        .padding(MousseSpacing.inset)) {
        if (request.approval) Text("Approval requested")
        for (question in request.questions) {
            SelectionContainer { Text(question.prompt) }
            for (option in question.options) {
                val options = selected[question.id].orEmpty()
                val chosen = option.id in options
                TextButton(enabled = !busy, onClick = {
                    if (request.approval && request.questions.size == 1) {
                        submit(mapOf(question.id to listOf(option.id)))
                    } else {
                        selected = selected + (question.id to when {
                            !question.multiple -> listOf(option.id)
                            chosen -> options - option.id
                            else -> options + option.id
                        })
                        if (!question.multiple) custom = custom - question.id
                    }
                }) { Text(if (chosen) "✓ " + option.label else option.label) }
            }
            if (!request.approval) {
                OutlinedTextField(custom[question.id].orEmpty(), { custom = custom + (question.id to it) },
                    enabled = !busy, label = { Text("Or reply in your own words") })
            }
        }
        for (note in request.notes) Text(note)
        if (!request.approval || request.questions.size > 1) {
            TextButton(enabled = !busy && answers.values.none { it.isEmpty() }, onClick = { submit(answers) }) {
                Text("Submit answers")
            }
        }
    }
}
