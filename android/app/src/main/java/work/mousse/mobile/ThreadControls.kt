
package work.mousse.mobile

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedTextField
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
    var guidance by remember(state.runId) { mutableStateOf("") }
    var picking by remember { mutableStateOf(false) }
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
            OutlinedTextField(guidance, { guidance = it }, label = { Text("Steer") })
            TextButton(enabled = !busy && guidance.isNotBlank(), onClick = {
                val message = guidance
                perform { controls.steer(run, message).also { if (it == null) guidance = "" } }
            }) { Text("Steer") }
        }
        TextButton(enabled = !busy && state.failure == null && state.loaded, onClick = { picking = true }) {
            Text(state.modelId?.let { "Model: $it" } ?: "Choose model")
        }
        for (request in state.requests) key(request.id) {
            ThreadRequestCard(request, busy) { answer -> perform { controls.answer(request.id, answer) } }
        }
    }
    if (picking) {
        ModelPicker(controls, { picking = false }) { model ->
            val revision = state.settingsRevision
            picking = false
            perform { controls.setModel(model, revision) }
        }
    }
}

@Composable
private fun ModelPicker(controls: MobileThreadActions, close: () -> Unit, select: (MobileModel) -> Unit) {
    var models by remember { mutableStateOf<MobileModels?>(null) }
    LaunchedEffect(controls) {
        val catalog = controls.watchCatalog()
        try {
            var next = catalog.current()
            var refresh = true
            while (true) {
                val failure = next.failure
                if (failure != null) {
                    models = MobileModels(null, emptyList(), MobileActionFailure(failure, next.reason ?: failure.label))
                    refresh = true
                } else if (next.loaded && (refresh || models?.revision != next.modelRevision)) {
                    models = controls.models(next.modelRevision)
                    refresh = false
                }
                next = catalog.next(next.revision)
            }
        } finally {
            catalog.stop()
            catalog.destroy()
        }
    }
    val current = models
    AlertDialog(
        onDismissRequest = close,
        title = { Text("Choose model") },
        confirmButton = { TextButton(onClick = close) { Text("Close") } },
        text = {
            when {
                current == null -> Text("Loading models…")
                current.failure != null -> Text(current.failure!!.reason)
                current.choices.isEmpty() -> Text("No models available")
                else -> LazyColumn {
                    items(current.choices) { model ->
                        TextButton(onClick = { select(model) }) { Text(model.label) }
                    }
                }
            }
        }
    )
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
    Column(Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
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
