package work.mousse.mobile

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedback
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.MobileActionFailure
import uniffi.mousse_mobile_core.MobileConversation
import uniffi.mousse_mobile_core.MobileModel
import uniffi.mousse_mobile_core.MobileModels
import uniffi.mousse_mobile_core.MobileThreadActions
import uniffi.mousse_mobile_core.composerEffort

/** The thread's controls, each a collapsible section of the controls sheet and of an empty thread. */
internal enum class ThreadSetting(val title: String) { Model("Model"), Effort("Effort"), Access("Access") }

/**
 * A thread's model, effort and access: the computer's choices (its model catalogue, read again when it changes), the
 * recent models picked on this phone, and saving a choice, which applies at once. One holder per open thread, shared by
 * the title bar's controls button, its sheet and the empty thread's inline sections.
 */
@Stable
internal class ThreadSettings(
    private val controls: MobileThreadActions,
    private val recent: SharedPreferences,
    private val computer: String,
    private val scope: CoroutineScope,
    private val haptics: HapticFeedback,
) {
    var catalog by mutableStateOf<MobileModels?>(null)
        private set
    /** A choice is on its way to the computer; sends wait for it. */
    var saving by mutableStateOf(false)
        private set
    var failure by mutableStateOf<String?>(null)
        private set

    fun selection(state: MobileConversation) = state.model ?: catalog?.defaultModel

    /** The catalogue's entry for the thread's model, or null while unknown or unavailable. */
    fun model(state: MobileConversation): MobileModel? {
        val selected = selection(state) ?: return null
        return catalog?.choices?.firstOrNull {
            it.id == selected.id && (if (selected.instance != null) it.instance == selected.instance else it.provider == selected.provider)
        }
    }

    fun accessChoices(): List<String> = catalog?.accessChoices.orEmpty()

    fun access(state: MobileConversation): String? {
        val choices = accessChoices()
        val requested = state.access ?: catalog?.defaultAccess
        return requested?.takeIf { choices.isEmpty() || it in choices } ?: choices.lastOrNull()
    }

    fun available(state: MobileConversation, enabled: Boolean) =
        enabled && !saving && state.failure == null && state.settingsRevision != null

    /** Effort is left out only when the model is known to have no effort choices and none is saved. */
    fun showsEffort(state: MobileConversation): Boolean {
        val model = model(state)
        return selection(state)?.effort != null || model == null || model.efforts.isNotEmpty()
    }

    /** The provider's mark, as desktop's model button: the chosen model's provider, else the saved one's. */
    fun mark(state: MobileConversation): MousseIcon {
        val model = model(state)
        val selection = selection(state)
        return providerIcon(model?.instance ?: model?.provider ?: selection?.instance ?: selection?.provider, selection?.id)
    }

    fun recentKeys(): List<String> = recent.getString(computer, null).orEmpty().split('\n').filter { it.isNotEmpty() }

    suspend fun watchCatalog() {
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

    private fun save(state: MobileConversation, action: suspend (ULong) -> MobileActionFailure?) {
        val revision = state.settingsRevision ?: return
        if (saving || state.failure != null) return
        saving = true
        failure = null
        scope.launch {
            try {
                failure = action(revision)?.reason
                if (failure == null) haptics.performHapticFeedback(HapticFeedbackType.LongPress)
            } finally {
                saving = false
            }
        }
    }

    fun saveModel(state: MobileConversation, item: MobileModel, effort: String?) = save(state) { revision ->
        val error = controls.setModel(item, effort, revision)
        if (error == null) {
            val key = modelKey(item)
            recent.edit().putString(computer, (listOf(key) + recentKeys().filter { it != key }).take(5).joinToString("\n")).apply()
        }
        error
    }

    fun saveAccess(state: MobileConversation, mode: String) = save(state) { controls.setAccess(mode, it) }
}

@Composable
internal fun rememberThreadSettings(controls: MobileThreadActions, computer: String): ThreadSettings {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val haptics = LocalHapticFeedback.current
    val settings = remember(controls, computer) {
        ThreadSettings(controls, context.getSharedPreferences("composer-models", Context.MODE_PRIVATE), computer, scope, haptics)
    }
    LaunchedEffect(settings) { settings.watchCatalog() }
    return settings
}

/**
 * The title bar's controls button: the thread's provider mark, opening the controls sheet. Full access, the one mode
 * that acts without asking, adds desktop's shield in the warning colour at its corner, so it shows at a glance without
 * a word in the composer.
 */
@Composable
internal fun ThreadSettingsButton(settings: ThreadSettings, state: MobileConversation, onClick: () -> Unit) {
    val c = Mousse.colors
    val model = settings.model(state)?.label ?: settings.selection(state)?.id
    val access = settings.access(state)
    val full = access == "full"
    Box(
        Modifier.size(MousseTokens.touch).clip(CircleShape)
            .clickable(role = Role.Button, onClickLabel = "Thread controls", onClick = onClick)
            .semantics {
                contentDescription = listOfNotNull("Thread controls", model, access?.let(::accessLabel)).joinToString(", ")
            },
        contentAlignment = Alignment.Center,
    ) {
        Icon(settings.mark(state), c.text, size = 22.dp)
        if (full) {
            Box(
                Modifier.align(Alignment.Center).padding(start = 18.dp, top = 18.dp).size(16.dp).clip(CircleShape)
                    .background(c.chrome).border(1.dp, c.chrome, CircleShape),
                contentAlignment = Alignment.Center,
            ) { Icon(MousseIcons.accessFull, c.warning, size = 13.dp, weight = 2f) }
        }
    }
}

/** The controls sheet the title bar's button opens: the same sections as an empty thread shows inline. */
@Composable
internal fun ThreadSettingsSheet(settings: ThreadSettings, state: MobileConversation, enabled: Boolean, onDismiss: () -> Unit) {
    MousseSheet("Thread", onDismiss) {
        ThreadSettingsSections(settings, state, enabled, Modifier.padding(horizontal = MousseTokens.space2))
    }
}

/**
 * The thread's controls as collapsible rows: each shows its name and current value, so one glance tells what the thread
 * runs on, and opens in place to its choices (one open at a time). A choice applies at once and folds its row back with
 * the new value. Model has search, recent picks and the providers' groups, as desktop's model picker.
 */
@Composable
internal fun ThreadSettingsSections(
    settings: ThreadSettings,
    state: MobileConversation,
    enabled: Boolean,
    modifier: Modifier = Modifier,
    listHeight: Dp = 360.dp,
) {
    val c = Mousse.colors
    var open by rememberSaveable { mutableStateOf<ThreadSetting?>(null) }
    var query by rememberSaveable { mutableStateOf("") }
    val catalog = settings.catalog
    val model = settings.model(state)
    val selection = settings.selection(state)
    val access = settings.access(state)
    val available = settings.available(state, enabled)
    fun toggle(section: ThreadSetting) {
        query = ""
        open = if (open == section) null else section
    }
    Column(modifier.fillMaxWidth()) {
        SettingRow(
            ThreadSetting.Model, model?.label ?: selection?.id ?: "Default", settings.mark(state), c.text,
            open == ThreadSetting.Model, available, ::toggle,
        ) {
            ModelChoices(settings, state, catalog, query, { query = it }, listHeight) { open = null }
        }
        if (settings.showsEffort(state)) {
            Hairline(Modifier.padding(start = 52.dp))
            SettingRow(
                // With none saved, the level the model runs at, as desktop's chip says it (`composer_effort` in the core).
                ThreadSetting.Effort, composerEffort(selection?.effort, model?.efforts.orEmpty(), model?.defaultEffort) ?: "Default",
                effortIcon(selection?.effort), c.textSecondary, open == ThreadSetting.Effort, available, ::toggle,
            ) {
                when {
                    catalog != null && !catalog.canSetModel -> SheetNote("Update Mousse on this computer to change effort.")
                    model == null || model.efforts.isEmpty() -> SheetNote("This model has no effort choices.")
                    else -> {
                        ChoiceRow("Default", { settings.saveModel(state, model, null); open = null },
                            selected = selection?.effort == null, icon = effortIcon(null))
                        model.efforts.forEach { option ->
                            ChoiceRow(composerEffort(option, model.efforts, null) ?: option, { settings.saveModel(state, model, option); open = null },
                                selected = selection?.effort == option, icon = effortIcon(option))
                        }
                    }
                }
            }
        }
        Hairline(Modifier.padding(start = 52.dp))
        SettingRow(
            ThreadSetting.Access, access?.let(::accessLabel) ?: "Default", accessIcon(access),
            if (access == "full") c.warning else c.textSecondary, open == ThreadSetting.Access, available, ::toggle,
        ) {
            val choices = settings.accessChoices()
            if (catalog != null && choices.isEmpty()) SheetNote("Access settings are unavailable on this computer.")
            choices.forEach { mode ->
                ChoiceRow(accessLabel(mode), { settings.saveAccess(state, mode); open = null },
                    detail = accessDescription(mode), selected = mode == access, icon = accessIcon(mode))
            }
        }
        val problem = settings.failure
        when {
            problem != null -> SheetNote(problem, tone = Tone.Danger)
            catalog?.failure != null -> SheetNote(catalog.failure!!.reason, tone = Tone.Danger)
            catalog != null && selection != null && model == null ->
                SheetNote("The saved model is unavailable. Choose another model.", tone = Tone.Warning)
        }
    }
}

/** One collapsible row: icon, name, the current value and a chevron; its choices open under it on the same surface. */
@Composable
private fun SettingRow(
    section: ThreadSetting,
    value: String,
    icon: MousseIcon,
    iconTint: Color,
    open: Boolean,
    enabled: Boolean,
    toggle: (ThreadSetting) -> Unit,
    content: @Composable () -> Unit,
) {
    val c = Mousse.colors
    Column(Modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 52.dp).clip(MousseShapes.control)
                .clickable(enabled = enabled, role = Role.Button, onClickLabel = if (open) "Close" else "Change") { toggle(section) }
                .semantics(mergeDescendants = true) {
                    contentDescription = "${section.title}, $value"
                    stateDescription = if (open) "Open" else "Closed"
                }
                .alpha(if (enabled) 1f else 0.5f)
                .padding(horizontal = MousseTokens.space3),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.size(28.dp), contentAlignment = Alignment.Center) { Icon(icon, iconTint, size = 19.dp) }
            Spacer(Modifier.width(MousseTokens.space3))
            Text(section.title, style = Mousse.type.body, color = c.text)
            Spacer(Modifier.width(MousseTokens.space3))
            Text(value, style = Mousse.type.callout, color = c.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f), textAlign = androidx.compose.ui.text.style.TextAlign.End)
            Spacer(Modifier.width(6.dp))
            Icon(MousseIcons.chevronDown, c.textMuted, size = 15.dp, modifier = Modifier.rotate(if (open) 180f else 0f))
        }
        val reduce = Mousse.reduceMotion
        AnimatedVisibility(
            open,
            enter = if (reduce) fadeIn(tween(0)) else expandVertically(tween(200)) + fadeIn(tween(160)),
            exit = if (reduce) fadeOut(tween(0)) else shrinkVertically(tween(180)) + fadeOut(tween(120)),
        ) {
            Column(Modifier.fillMaxWidth().padding(bottom = MousseTokens.space2)) { content() }
        }
    }
}

@Composable
private fun ModelChoices(
    settings: ThreadSettings,
    state: MobileConversation,
    catalog: MobileModels?,
    query: String,
    onQuery: (String) -> Unit,
    listHeight: Dp,
    picked: () -> Unit,
) {
    val error = catalog?.failure
    when {
        catalog == null -> Column(Modifier.semantics { contentDescription = "Loading models" }) { SkeletonRows(3, leading = false) }
        error != null -> SheetNote(error.reason, tone = Tone.Danger)
        !catalog.canSetModel -> SheetNote("Update Mousse on this computer to change the model.")
        else -> {
            SearchField(query, onQuery, "Search models", Modifier.padding(horizontal = MousseTokens.space2, vertical = MousseTokens.space1))
            val visible = catalog.choices.filter {
                query.isBlank() || "${it.providerLabel} ${it.label} ${it.id}".contains(query.trim(), ignoreCase = true)
            }
            val byKey = visible.associateBy(::modelKey)
            val recents = if (query.isBlank()) settings.recentKeys().mapNotNull(byKey::get) else emptyList()
            val groups = visible.groupBy { it.providerLabel }.toSortedMap()
            val selection = settings.selection(state)
            val selectedKey = settings.model(state)?.let(::modelKey)
            fun pick(item: MobileModel) {
                val selected = selectedKey == modelKey(item)
                settings.saveModel(state, item, selection?.effort?.takeIf { selected })
                picked()
            }
            LazyColumn(Modifier.fillMaxWidth().heightIn(max = listHeight)) {
                if (recents.isNotEmpty()) {
                    item(key = "recent") { SectionLabel("Recent", icon = MousseIcons.recent) }
                    items(recents, key = { "recent:" + modelKey(it) }) { item ->
                        ModelRow(item, selectedKey == modelKey(item), item.providerLabel) { pick(item) }
                    }
                }
                for ((provider, models) in groups) {
                    // Each provider's mark over its models, as desktop's picker: by instance, so a second account keeps its logo.
                    item(key = "group:$provider") { SectionLabel(provider, icon = providerIcon(models.first().instance ?: models.first().provider)) }
                    val duplicateLabels = models.groupingBy { it.label }.eachCount()
                    items(models, key = { "model:" + modelKey(it) }) { item ->
                        val account = item.instance.takeIf { (duplicateLabels[item.label] ?: 0) > 1 }
                        ModelRow(item, selectedKey == modelKey(item), account) { pick(item) }
                    }
                }
                if (visible.isEmpty()) item(key = "none") {
                    SheetNote(if (query.isBlank()) "No models available" else "No matching models")
                }
            }
        }
    }
}

@Composable
private fun ModelRow(model: MobileModel, selected: Boolean, detail: String?, select: () -> Unit) {
    ChoiceRow(model.label, select, Modifier.semantics { contentDescription = model.label + ", " + model.providerLabel },
        detail = detail, selected = selected, icon = providerIcon(model.instance ?: model.provider, model.id))
}

private fun modelKey(model: MobileModel) = listOf(model.provider, model.instance.orEmpty(), model.id).joinToString("\u001f")

internal fun accessLabel(mode: String) = when (mode) {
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
