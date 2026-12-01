package work.mousse.mobile

/*
 * Which catalogue icon a screen draws for a provider, a model, a file, an effort, an access mode, a route and a
 * thread state. Provider and model rules are desktop's (src/renderer/lib/providerIcons.tsx, src/shared/modelVariants.ts),
 * from design/mobile-icon-map.json; the iOS copy is ios/MousseUI/Sources/MousseUI/MousseIconKeys.swift.
 */

private val DRIVER_PREFIX = Regex("^[a-z-]+:.")

/**
 * The logo key a provider instance or llmProvider id shows (desktop's normalizeProviderId): `claude:work` is
 * `claude`, `codex` and `pi:openai` are `openai`, an `acp:` entry is its registry agent's brand or `acp`.
 */
fun providerKey(providerId: String): String {
    var id = providerId.trim().lowercase()
    if (id.startsWith("acp:")) return MousseIconRules.acpAgents[id.substring(4)] ?: "acp"
    if (id.startsWith("pi:") && id.length > 3) id = id.substring(3)
    else if (DRIVER_PREFIX.containsMatchIn(id)) id = id.substring(0, id.indexOf(':'))
    for ((kind, text, key) in MousseIconRules.provider) {
        val hit = when (kind) {
            0 -> id == text
            1 -> id.startsWith(text)
            else -> id.contains(text)
        }
        if (hit) return key
    }
    return id
}

/** A model's maker from its id and label (desktop's inferModelBrand); else [provider] itself, empty when none. */
fun modelBrand(modelId: String, label: String = "", provider: String = ""): String {
    if (provider in MousseIconRules.modelHosts) return provider
    MousseIconRules.modelPath.find(modelId.lowercase())?.let { return MousseIconRules.modelPathBrands.getValue(it.groupValues[1]) }
    val haystack = "$modelId $label".lowercase()
    for ((brand, word, start) in MousseIconRules.modelWords) {
        if (word.containsMatchIn(haystack) || start?.containsMatchIn(haystack) == true) return brand
    }
    return provider.lowercase()
}

/**
 * The mark for a provider instance or llmProvider id; a thread with no provider shows its model's maker. Anything
 * without a logo shows the generic mark, as on desktop.
 */
fun providerIcon(provider: String?, model: String? = null): MousseIcon {
    val key = when {
        !provider.isNullOrBlank() -> providerKey(provider)
        !model.isNullOrBlank() -> modelBrand(model)
        else -> ""
    }
    return MousseMarks.byKey[key] ?: MousseIcons.provider
}

/** The line icon's name for a file, by its extension (design/mobile-icon-map.json). */
fun fileIconName(name: String): String {
    val dot = name.lastIndexOf('.')
    val extension = if (dot > 0) name.substring(dot + 1).lowercase() else ""
    return MousseIconRules.fileTypes[extension] ?: "file"
}

fun fileIcon(name: String, directory: Boolean = false): MousseIcon =
    if (directory) MousseIcons.folder else MousseIcons.byName[fileIconName(name)] ?: MousseIcons.file

/** An effort level as bars: low one, medium two, high three, anything above four; the model's default a gauge. */
fun effortIcon(effort: String?): MousseIcon = when (effort?.lowercase()) {
    null, "", "default" -> MousseIcons.gauge
    "none", "minimal", "low" -> MousseIcons.effortLow
    "medium" -> MousseIcons.effortMedium
    "high" -> MousseIcons.effortHigh
    else -> MousseIcons.effortMax
}

/** Desktop's access mode icons; an unknown mode shows Ask's, as on desktop. */
fun accessIcon(mode: String?): MousseIcon = when (mode) {
    "accept_edits" -> MousseIcons.accessEdits
    "auto" -> MousseIcons.accessAuto
    "full" -> MousseIcons.accessFull
    else -> MousseIcons.accessAsk
}

/** How the phone reaches a computer (`MobileReach.kind`): the same network, a tunnel or a relay. */
fun reachIcon(kind: String): MousseIcon = when (kind) {
    "network" -> MousseIcons.wifi
    "tunnel" -> MousseIcons.tunnel
    "relay" -> MousseIcons.relay
    else -> MousseIcons.link
}
