import Foundation

/// Which catalogue icon a screen draws for a provider, a model, a file, an effort, an access mode and a route. Provider
/// and model rules are desktop's (src/renderer/lib/providerIcons.tsx, src/shared/modelVariants.ts), from
/// design/mobile-icon-map.json; the Android copy is android/ui/.../MousseIconKeys.kt. Foundation only, so
/// scripts/check-icons.swift checks it on a Mac without the UI.
public enum MousseIconKeys {
    /// The logo key a provider instance or llmProvider id shows (desktop's normalizeProviderId): `claude:work` is
    /// `claude`, `codex` and `pi:openai` are `openai`, an `acp:` entry is its registry agent's brand or `acp`.
    public static func providerKey(_ providerId: String) -> String {
        var id = providerId.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if id.hasPrefix("acp:") { return MousseIconRules.acpAgents[String(id.dropFirst(4))] ?? "acp" }
        if id.hasPrefix("pi:") && id.count > 3 {
            id = String(id.dropFirst(3))
        } else if id.range(of: "^[a-z-]+:.", options: .regularExpression) != nil, let colon = id.firstIndex(of: ":") {
            id = String(id[..<colon])
        }
        for (kind, text, key) in MousseIconRules.provider {
            let hit: Bool
            switch kind {
            case 0: hit = id == text
            case 1: hit = id.hasPrefix(text)
            default: hit = id.contains(text)
            }
            if hit { return key }
        }
        return id
    }

    /// A model's maker from its id and label (desktop's inferModelBrand); else `provider` itself, empty when none.
    public static func modelBrand(_ modelId: String, label: String = "", provider: String = "") -> String {
        if MousseIconRules.modelHosts.contains(provider) { return provider }
        let lowered = modelId.lowercased()
        if let match = firstMatch(MousseIconRules.modelPath, in: lowered), match.numberOfRanges > 1,
           let range = Range(match.range(at: 1), in: lowered), let brand = MousseIconRules.modelPathBrands[String(lowered[range])] {
            return brand
        }
        let haystack = "\(modelId) \(label)".lowercased()
        for (brand, word, start) in MousseIconRules.modelWords {
            if firstMatch(word, in: haystack) != nil || (!start.isEmpty && firstMatch(start, in: haystack) != nil) { return brand }
        }
        return provider.lowercased()
    }

    /// The logo a provider shows (else, with no provider, its model's maker), aliases resolved; nil for the generic mark.
    public static func markKey(provider: String?, model: String? = nil) -> String? {
        let key: String
        if let provider, !provider.trimmingCharacters(in: .whitespaces).isEmpty {
            key = providerKey(provider)
        } else if let model, !model.trimmingCharacters(in: .whitespaces).isEmpty {
            key = modelBrand(model)
        } else {
            return nil
        }
        guard MousseIconRules.markKeys.contains(key) else { return nil }
        return MousseIconRules.aliases[key] ?? key
    }

    /// The line icon's name for a file, by its extension.
    public static func fileIconName(_ name: String) -> String {
        guard let dot = name.lastIndex(of: "."), dot > name.startIndex else { return "file" }
        return MousseIconRules.fileTypes[String(name[name.index(after: dot)...]).lowercased()] ?? "file"
    }

    public static func effortIconName(_ effort: String?) -> String {
        switch effort?.lowercased() {
        case nil, "", "default": return "gauge"
        case "none", "minimal", "low": return "effortLow"
        case "medium": return "effortMedium"
        case "high": return "effortHigh"
        default: return "effortMax"
        }
    }

    public static func accessIconName(_ mode: String?) -> String {
        switch mode {
        case "accept_edits": return "accessEdits"
        case "auto": return "accessAuto"
        case "full": return "accessFull"
        default: return "accessAsk"
        }
    }

    public static func reachIconName(_ kind: String) -> String {
        switch kind {
        case "network": return "wifi"
        case "tunnel": return "tunnel"
        case "relay": return "relay"
        default: return "link"
        }
    }

    private static var patterns: [String: NSRegularExpression] = [:]
    private static let lock = NSLock()

    private static func firstMatch(_ pattern: String, in text: String) -> NSTextCheckingResult? {
        lock.lock()
        let regex = patterns[pattern] ?? (try? NSRegularExpression(pattern: pattern))
        patterns[pattern] = regex
        lock.unlock()
        return regex?.firstMatch(in: text, range: NSRange(text.startIndex..., in: text))
    }
}
