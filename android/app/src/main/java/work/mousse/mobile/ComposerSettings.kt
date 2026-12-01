package work.mousse.mobile

import android.content.Context
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.*

private enum class SettingsPicker { Model, Effort, Access }

/**
 * The thread's model, effort and access under the composer's field, as desktop's quiet footer buttons. Each opens a
 * sheet with the computer's choices; a choice saves at once.
 */
@Composable
internal fun ComposerSettings(
    controls: MobileThreadActions,
    state: MobileConversation,
    computer: String,
    enabled: Boolean,
    saving: Boolean,
    setSaving: (Boolean) -> Unit,
    leading: @Composable () -> Unit = {},
) {
    val c = Mousse.colors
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

    fun open(choice: SettingsPicker) {
        query = ""
        picker = choice
    }

    // Effort is left out only when the model is known to have no effort choices and none is saved.
    // With none saved, the level the model runs at, as desktop's chip says it (`composer_effort` in the core).
    val effort = composerEffort(selection?.effort, model?.efforts.orEmpty(), model?.defaultEffort)
    val showEffort = effort != null || model == null || model.efforts.isNotEmpty()
    Column(Modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp, bottom = 2.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            leading()
            val modelName = model?.label ?: selection?.id
            // The provider's mark, as desktop's model button: the chosen model's provider, else the saved one's.
            val mark = providerIcon(model?.instance ?: model?.provider ?: selection?.instance ?: selection?.provider, selection?.id)
            SettingButton(
                modelName ?: "Model", modelName?.let { "Model, $it" } ?: "Model", available, { open(SettingsPicker.Model) },
                Modifier.weight(1f, fill = false), icon = mark, iconTint = c.text,
            )
            if (showEffort) {
                SettingButton(effort ?: "Effort", effort?.let { "Effort, $it" } ?: "Effort", available, { open(SettingsPicker.Effort) },
                    icon = effortIcon(selection?.effort))
            }
            val accessName = access?.let(::accessLabel)
            SettingButton(
                when (access) {
                    "accept_edits" -> "Edits"
                    "full" -> "Full"
                    else -> accessName ?: "Access"
                },
                accessName?.let { "Access, $it" } ?: "Access", available, { open(SettingsPicker.Access) },
                icon = accessIcon(access), iconTint = if (access == "full") c.warning else c.textSecondary,
            )
        }
        if (failure != null) {
            Text(failure.orEmpty(), style = Mousse.type.footnote, color = c.danger, modifier = Modifier.padding(start = 10.dp, bottom = 6.dp))
        } else if (catalog != null && catalog?.failure == null && selection != null && model == null) {
            Text("The saved model is unavailable. Choose another model.", style = Mousse.type.footnote, color = c.warning,
                modifier = Modifier.padding(start = 10.dp, bottom = 6.dp))
        }
    }

    val shown = picker ?: return
    MousseSheet(shown.name, { picker = null }) {
        val current = catalog
        val error = current?.failure
        when {
            current == null -> Column(Modifier.semantics { contentDescription = "Loading settings…" }) { SkeletonRows(4, leading = false) }
            error != null -> SheetNote(error.reason, tone = Tone.Danger)
            shown != SettingsPicker.Access && !current.canSetModel ->
                SheetNote("Update Mousse on this computer to change ${shown.name.lowercase()}.")
            shown == SettingsPicker.Model -> {
                SearchField(query, { query = it }, "Search models", Modifier.padding(horizontal = MousseTokens.space4))
                val visible = current.choices.filter {
                    query.isBlank() || "${it.providerLabel} ${it.label} ${it.id}".contains(query.trim(), ignoreCase = true)
                }
                val byKey = visible.associateBy(::modelKey)
                val recents = if (query.isBlank()) recent.getString(computer, null).orEmpty().split('\n')
                    .mapNotNull(byKey::get) else emptyList()
                val groups = visible.groupBy { it.providerLabel }.toSortedMap()
                // Each provider's mark over its models, as desktop's picker: by instance, so a second account keeps its logo.
                fun markOf(item: MobileModel) = providerIcon(item.instance ?: item.provider)
                val selectedKey = model?.let(::modelKey)
                LazyColumn(Modifier.fillMaxWidth().heightIn(max = 480.dp).padding(top = MousseTokens.space2)) {
                    if (recents.isNotEmpty()) {
                        item { SectionLabel("Recent", icon = MousseIcons.recent) }
                        items(recents) { item ->
                            val selected = selectedKey == modelKey(item)
                            ModelRow(item, selected, item.providerLabel) { saveModel(item, selection?.effort?.takeIf { selected }) }
                        }
                    }
                    for ((provider, models) in groups) {
                        item { SectionLabel(provider, icon = markOf(models.first())) }
                        val duplicateLabels = models.groupingBy { it.label }.eachCount()
                        items(models) { item ->
                            val selected = selectedKey == modelKey(item)
                            val account = item.instance.takeIf { (duplicateLabels[item.label] ?: 0) > 1 }
                            ModelRow(item, selected, account) { saveModel(item, selection?.effort?.takeIf { selected }) }
                        }
                    }
                    if (visible.isEmpty()) item {
                        SheetNote(if (query.isBlank()) "No models available" else "No matching models")
                    }
                }
            }
            shown == SettingsPicker.Effort -> {
                if (model == null || model.efforts.isEmpty()) SheetNote("This model has no effort choices.")
                else {
                    ChoiceRow("Default", { saveModel(model, null) }, selected = selection?.effort == null, icon = effortIcon(null))
                    model.efforts.forEach { option ->
                        ChoiceRow(option.replaceFirstChar { it.uppercase() }, { saveModel(model, option) },
                            selected = selection?.effort == option, icon = effortIcon(option))
                    }
                }
            }
            else -> {
                if (choices.isEmpty()) SheetNote("Access settings are unavailable on this computer.")
                choices.forEach { mode ->
                    ChoiceRow(accessLabel(mode), { save { controls.setAccess(mode, it) } },
                        detail = accessDescription(mode), selected = mode == access, icon = accessIcon(mode))
                }
            }
        }
    }
}

/** A footer button: an optional icon, the current value, and a small chevron, with a 48dp touch target. */
@Composable
private fun SettingButton(
    text: String,
    label: String,
    enabled: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: MousseIcon? = null,
    iconTint: androidx.compose.ui.graphics.Color = Mousse.colors.textSecondary,
) {
    val c = Mousse.colors
    Row(
        modifier.heightIn(min = MousseTokens.touch)
            .clip(MousseShapes.pill)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = label }
            .alpha(if (enabled) 1f else 0.5f)
            .padding(horizontal = 8.dp),
        horizontalArrangement = Arrangement.Start,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Icon(icon, iconTint, size = 15.dp)
            Spacer(Modifier.width(5.dp))
        }
        Text(text, style = Mousse.type.footnote, color = c.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f, fill = false))
        Spacer(Modifier.width(2.dp))
        Icon(MousseIcons.chevronDown, c.textMuted, size = 13.dp)
    }
}

@Composable
private fun ModelRow(model: MobileModel, selected: Boolean, detail: String?, select: () -> Unit) {
    ChoiceRow(model.label, select, Modifier.semantics { contentDescription = model.label + ", " + model.providerLabel },
        detail = detail, selected = selected, icon = providerIcon(model.instance ?: model.provider, model.id))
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
