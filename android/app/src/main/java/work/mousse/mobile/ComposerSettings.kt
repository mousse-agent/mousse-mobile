package work.mousse.mobile

import android.content.Context
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AssistChip
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.*

private enum class SettingsPicker { Model, Effort, Access }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ComposerSettings(
    controls: MobileThreadActions,
    state: MobileConversation,
    computer: String,
    enabled: Boolean,
    saving: Boolean,
    setSaving: (Boolean) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val haptics = LocalHapticFeedback.current
    val context = LocalContext.current
    val recent = remember(computer) { context.getSharedPreferences("composer-models", Context.MODE_PRIVATE) }
    var catalog by remember(controls) { mutableStateOf<MobileModels?>(null) }
    var picker by remember { mutableStateOf<SettingsPicker?>(null) }
    var query by remember { mutableStateOf("") }
    var failure by remember { mutableStateOf<String?>(null) }
    val selection = state.model ?: catalog?.defaultModel
    val model = selection?.let { selected ->
        catalog?.choices?.firstOrNull {
            it.id == selected.id && (if (selected.instance != null) it.instance == selected.instance
            else it.provider == selected.provider)
        }
    }
    val choices = catalog?.accessChoices.orEmpty()
    val requested = state.access ?: catalog?.defaultAccess
    val access = requested?.takeIf { choices.isEmpty() || it in choices } ?: choices.lastOrNull()
    val revision = state.settingsRevision
    val available = enabled && !saving && state.failure == null && revision != null

    LaunchedEffect(controls) {
        val watcher = controls.watchCatalog()
        try {
            var next = watcher.current()
            var refresh = true
            while (true) {
                if (next.loaded && next.failure == null && (refresh || catalog?.revision != next.modelRevision)) {
                    catalog = controls.models(next.modelRevision)
                    refresh = false
                } else if (next.failure != null) {
                    refresh = true
                }
                next = watcher.next(next.revision)
            }
        } finally {
            watcher.stop()
            watcher.destroy()
        }
    }

    fun save(action: suspend (ULong) -> MobileActionFailure?) {
        if (!available) return
        picker = null
        setSaving(true)
        failure = null
        scope.launch {
            try {
                failure = action(revision)?.reason
                if (failure == null) haptics.performHapticFeedback(HapticFeedbackType.LongPress)
            } finally {
                setSaving(false)
            }
        }
    }

    fun saveModel(item: MobileModel, effort: String?) = save { currentRevision ->
        val error = controls.setModel(item, effort, currentRevision)
        if (error == null) {
            val key = modelKey(item)
            val previous = recent.getString(computer, null).orEmpty().split('\n')
            recent.edit().putString(computer, (listOf(key) + previous.filter { it.isNotEmpty() && it != key })
                .take(5).joinToString("\n")).apply()
        }
        error
    }

    Column(Modifier.fillMaxWidth()) {
        Row(horizontalArrangement = Arrangement.spacedBy(MousseSpacing.small)) {
            listOf(
                SettingsPicker.Model to (model?.label ?: selection?.id),
                SettingsPicker.Effort to selection?.effort?.replaceFirstChar { it.uppercase() },
                SettingsPicker.Access to access?.let(::accessLabel),
            ).forEach { (choice, value) ->
                AssistChip(
                    enabled = available,
                    onClick = { query = ""; picker = choice },
                    modifier = (if (choice == SettingsPicker.Model) Modifier.weight(1f) else Modifier)
                        .semantics { contentDescription = value?.let { "${choice.name}, $it" } ?: choice.name },
                    label = {
                        val label = if (choice == SettingsPicker.Access) when (access) {
                            "accept_edits" -> "Edits"
                            "full" -> "Full"
                            else -> value
                        } else value
                        Text(label ?: choice.name, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    },
                )
            }
        }
        if (failure != null) {
            Text(failure.orEmpty(), style = MaterialTheme.typography.bodySmall)
        } else if (catalog != null && catalog?.failure == null && selection != null && model == null) {
            Text("The saved model is unavailable. Choose another model.", style = MaterialTheme.typography.bodySmall)
        }
    }

    val open = picker
    if (open != null) ModalBottomSheet(onDismissRequest = { picker = null }) {
        Text(open.name, Modifier.padding(horizontal = MousseSpacing.inset), style = MaterialTheme.typography.titleLarge)
        val current = catalog
        val error = current?.failure
        if (current == null || error != null) {
            Text(error?.reason ?: "Loading settings…", Modifier.padding(20.dp))
        } else if (open != SettingsPicker.Access && !current.canSetModel) {
            GroupLabel("Update Mousse on this computer to change ${open.name.lowercase()}.")
        } else when (open) {
            SettingsPicker.Model -> {
                OutlinedTextField(query, { query = it }, singleLine = true, label = { Text("Search models") },
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp))
                val visible = current.choices.filter {
                    query.isBlank() || "${it.providerLabel} ${it.label} ${it.id}".contains(query.trim(), ignoreCase = true)
                }
                val byKey = visible.associateBy(::modelKey)
                val recents = if (query.isBlank()) recent.getString(computer, null).orEmpty().split('\n')
                    .mapNotNull(byKey::get) else emptyList()
                val groups = visible.groupBy { it.providerLabel }.toSortedMap()
                LazyColumn(Modifier.fillMaxWidth().heightIn(max = 480.dp).padding(horizontal = 12.dp)) {
                    if (recents.isNotEmpty()) {
                        item { GroupLabel("Recent") }
                        items(recents) { item ->
                            val selected = model?.let(::modelKey) == modelKey(item)
                            ModelRow(item, selected, item.providerLabel) {
                                saveModel(item, selection?.effort?.takeIf { selected })
                            }
                        }
                    }
                    for ((provider, models) in groups) {
                        item { GroupLabel(provider) }
                        val duplicateLabels = models.groupingBy { it.label }.eachCount()
                        items(models) { item ->
                            val selected = model?.let(::modelKey) == modelKey(item)
                            val account = item.instance.takeIf { (duplicateLabels[item.label] ?: 0) > 1 }
                            ModelRow(item, selected, account) {
                                saveModel(item, selection?.effort?.takeIf { selected })
                            }
                        }
                    }
                    if (visible.isEmpty()) item {
                        GroupLabel(if (query.isBlank()) "No models available" else "No matching models")
                    }
                }
            }
            SettingsPicker.Effort -> {
                if (model == null || model.efforts.isEmpty()) GroupLabel("This model has no effort choices.")
                else {
                    TextButton(onClick = { saveModel(model, null) }) { Text("Default") }
                    model.efforts.forEach { effort ->
                        TextButton(onClick = { saveModel(model, effort) }) { Text(effort.replaceFirstChar { it.uppercase() }) }
                    }
                }
            }
            SettingsPicker.Access -> {
                if (choices.isEmpty()) GroupLabel("Access settings are unavailable on this computer.")
                choices.forEach { mode ->
                    TextButton(onClick = { save { controls.setAccess(mode, it) } }) {
                        Column(Modifier.fillMaxWidth()) {
                            Text(accessLabel(mode))
                            Text(accessDescription(mode), style = MaterialTheme.typography.bodySmall)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun GroupLabel(label: String) {
    Text(label, Modifier.padding(horizontal = 12.dp, vertical = 8.dp), style = MaterialTheme.typography.labelLarge)
}

@Composable
private fun ModelRow(model: MobileModel, selected: Boolean, detail: String?, select: () -> Unit) {
    TextButton(onClick = select, modifier = Modifier.semantics { contentDescription = model.label + ", " + model.providerLabel }) {
        Row(Modifier.fillMaxWidth()) {
            Column {
                Text(model.label)
                detail?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
            }
            Spacer(Modifier.weight(1f))
            if (selected) Text("✓")
        }
    }
}

private fun modelKey(model: MobileModel) = listOf(model.provider, model.instance.orEmpty(), model.id).joinToString("\u001f")

private fun accessLabel(mode: String) = when (mode) {
    "ask" -> "Ask"
    "accept_edits" -> "Accept edits"
    "auto" -> "Auto"
    "full" -> "Full access"
    else -> mode
}

private fun accessDescription(mode: String) = when (mode) {
    "ask" -> "Ask before making changes."
    "accept_edits" -> "Allow edits. Ask for other actions."
    "auto" -> "The agent handles routine approvals."
    else -> "Allow the agent to act without asking."
}
