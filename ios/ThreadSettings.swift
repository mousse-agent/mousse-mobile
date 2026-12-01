import SwiftUI
import UIKit

/// The thread's controls, each a collapsible section of the controls sheet and of an empty thread.
enum ThreadSetting: String {
    case model = "Model", effort = "Effort", access = "Access"
}

/// A thread's model, effort and access: the computer's choices (its model catalogue, read again when it changes), the
/// recent models picked on this phone, and saving a choice, which applies at once. One per open thread, shared by the
/// title bar's controls button, its sheet and the empty thread's inline sections.
@MainActor
final class ThreadSettings: ObservableObject {
    let controls: MobileThreadActions
    let computer: String
    @Published private(set) var catalog: MobileModels?
    /// A choice is on its way to the computer; sends wait for it.
    @Published private(set) var saving = false
    @Published private(set) var failure: String?

    init(controls: MobileThreadActions, computer: String) {
        self.controls = controls
        self.computer = computer
    }

    func selection(_ state: MobileConversation) -> MobileModelSelection? { state.model ?? catalog?.defaultModel }

    /// The catalogue's entry for the thread's model, or nil while unknown or unavailable.
    func model(_ state: MobileConversation) -> MobileModel? {
        guard let selection = selection(state) else { return nil }
        return catalog?.choices.first {
            $0.id == selection.id && (selection.instance != nil ? $0.instance == selection.instance : $0.provider == selection.provider)
        }
    }

    var accessChoices: [String] { catalog?.accessChoices ?? [] }

    func access(_ state: MobileConversation) -> String? {
        let choices = accessChoices
        if let requested = state.access ?? catalog?.defaultAccess, choices.isEmpty || choices.contains(requested) {
            return requested
        }
        return choices.last
    }

    func available(_ state: MobileConversation, enabled: Bool) -> Bool {
        enabled && !saving && state.failure == nil && state.settingsRevision != nil
    }

    /// Effort is left out only when the model is known to have no effort choices and none is saved.
    func showsEffort(_ state: MobileConversation) -> Bool {
        let model = model(state)
        return selection(state)?.effort != nil || model == nil || !(model?.efforts.isEmpty ?? true)
    }

    /// The provider's mark, as desktop's model button: the chosen model's provider, else the saved one's.
    func mark(_ state: MobileConversation) -> MousseIcon {
        let model = model(state)
        let selection = selection(state)
        return providerIcon(model?.instance ?? model?.provider ?? selection?.instance ?? selection?.provider, model: selection?.id)
    }

    private var recentKey: String { "phone-model-recents." + computer }
    var recentKeys: [String] { UserDefaults.standard.stringArray(forKey: recentKey) ?? [] }

    /// Reads the catalogue, and again whenever the computer says it changed, until the task is cancelled.
    func watchCatalog() async {
        do {
            let watcher = try controls.watchCatalog()
            await withTaskCancellationHandler {
                defer { watcher.stop() }
                var next = watcher.current()
                var refresh = true
                while !Task.isCancelled {
                    if next.loaded && next.failure == nil && (refresh || catalog?.revision != next.modelRevision) {
                        catalog = await controls.models(revision: next.modelRevision)
                        refresh = false
                    } else if next.failure != nil {
                        refresh = true
                    }
                    next = await watcher.next(after: next.revision)
                }
            } onCancel: { watcher.stop() }
        } catch {
            failure = "Couldn’t load settings."
        }
    }

    private func save(_ state: MobileConversation, _ action: @escaping (UInt64) async -> MobileActionFailure?) {
        guard let revision = state.settingsRevision, !saving, state.failure == nil else { return }
        saving = true
        failure = nil
        Task { @MainActor in
            if let error = await action(revision) { failure = error.reason }
            else { UISelectionFeedbackGenerator().selectionChanged() }
            saving = false
        }
    }

    func saveModel(_ state: MobileConversation, _ item: MobileModel, effort: String?) {
        let controls = controls
        save(state) { [weak self] revision in
            let error = await controls.setModel(model: item, effort: effort, revision: revision)
            if error == nil, let self {
                let key = modelKey(item)
                UserDefaults.standard.set(Array(([key] + self.recentKeys.filter { $0 != key }).prefix(5)), forKey: self.recentKey)
            }
            return error
        }
    }

    func saveAccess(_ state: MobileConversation, _ mode: String) {
        let controls = controls
        save(state) { await controls.setAccess(mode: mode, revision: $0) }
    }
}

/// Lets a view that holds settings without watching them (the thread screen) give a part of itself their changes.
struct WatchingSettings<Content: View>: View {
    @ObservedObject var settings: ThreadSettings
    @ViewBuilder let content: (ThreadSettings) -> Content

    var body: some View { content(settings) }
}

/// The title bar's controls button: the thread's provider mark, opening the controls sheet. Full access, the one mode
/// that acts without asking, adds desktop's shield in the warning colour at its corner, so it shows at a glance without a
/// word in the composer.
struct ThreadSettingsButton: View {
    @ObservedObject var settings: ThreadSettings
    let state: MobileConversation
    let action: () -> Void

    var body: some View {
        let model = settings.model(state)?.label ?? settings.selection(state)?.id
        let access = settings.access(state)
        Button(action: action) {
            IconView(icon: settings.mark(state), size: 22, color: MousseColor.text)
                .overlay {
                    if access == "full" {
                        IconView(icon: MousseIcons.accessFull, size: 13, color: MousseColor.warning, weight: 2)
                            .frame(width: 16, height: 16)
                            .background(MousseColor.chrome, in: Circle())
                            .overlay(Circle().stroke(MousseColor.chrome, lineWidth: 1))
                            .offset(x: 9, y: 9)
                    }
                }
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel((["Thread controls", model, access.map(accessLabel)] as [String?]).compactMap { $0 }.joined(separator: ", "))
    }
}

/// The controls sheet the title bar's button opens: the same sections as an empty thread shows inline.
struct ThreadSettingsSheet: View {
    let settings: ThreadSettings
    let state: MobileConversation
    var enabled = true
    let done: () -> Void

    var body: some View {
        NavigationView {
            ScrollView {
                ThreadSettingsSections(settings: settings, state: state, enabled: enabled, listHeight: nil)
                    .padding(.horizontal, MousseTokens.space2)
                    .padding(.vertical, MousseTokens.space2)
            }
            .mousseSheetSurface()
            .navigationTitle("Thread")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .navigationBarTrailing) {
                    Button("Done", action: done).font(MousseType.subhead).foregroundStyle(MousseColor.accentText)
                }
            }
        }
        .navigationViewStyle(.stack)
    }
}

/// The thread's controls as collapsible rows: each shows its name and current value, so one glance tells what the thread
/// runs on, and opens in place to its choices (one open at a time). A choice applies at once and folds its row back with
/// the new value. Model has search, recent picks and the providers' groups, as desktop's model picker. With a
/// `listHeight` the model list scrolls inside that height (inline in an empty thread); without one it grows with its
/// rows (in the sheet, which scrolls).
struct ThreadSettingsSections: View {
    @ObservedObject var settings: ThreadSettings
    let state: MobileConversation
    var enabled = true
    var listHeight: CGFloat? = 360
    @State private var open: ThreadSetting?
    @State private var query = ""
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let catalog = settings.catalog
        let model = settings.model(state)
        let selection = settings.selection(state)
        let access = settings.access(state)
        let available = settings.available(state, enabled: enabled)
        VStack(spacing: 0) {
            SettingRow(section: .model, value: model?.label ?? selection?.id ?? "Default", icon: settings.mark(state),
                       tint: MousseColor.text, open: open == .model, enabled: available, toggle: toggle) {
                modelChoices(catalog)
            }
            if settings.showsEffort(state) {
                Hairline(inset: 52)
                // With none saved, the level the model runs at, as desktop's chip says it (`composer_effort` in the core).
                SettingRow(section: .effort, value: composerEffort(saved: selection?.effort, efforts: model?.efforts ?? [],
                                                                   defaultEffort: model?.defaultEffort) ?? "Default",
                           icon: effortIcon(selection?.effort), tint: MousseColor.textSecondary, open: open == .effort,
                           enabled: available, toggle: toggle) {
                    if let catalog, !catalog.canSetModel {
                        SheetNote(text: "Update Mousse on this computer to change effort.")
                    } else if let model, !model.efforts.isEmpty {
                        ChoiceRow(title: "Default", selected: selection?.effort == nil, icon: effortIcon(nil)) {
                            pick { settings.saveModel(state, model, effort: nil) }
                        }
                        ForEach(model.efforts, id: \.self) { effort in
                            ChoiceRow(title: composerEffort(saved: effort, efforts: model.efforts, defaultEffort: nil) ?? effort, selected: selection?.effort == effort, icon: effortIcon(effort)) {
                                pick { settings.saveModel(state, model, effort: effort) }
                            }
                        }
                    } else {
                        SheetNote(text: "This model has no effort choices.")
                    }
                }
            }
            Hairline(inset: 52)
            SettingRow(section: .access, value: access.map(accessLabel) ?? "Default", icon: accessIcon(access),
                       tint: access == "full" ? MousseColor.warning : MousseColor.textSecondary, open: open == .access,
                       enabled: available, toggle: toggle) {
                if catalog != nil && settings.accessChoices.isEmpty {
                    SheetNote(text: "Access settings are unavailable on this computer.")
                }
                ForEach(settings.accessChoices, id: \.self) { mode in
                    ChoiceRow(title: accessLabel(mode), detail: accessDescription(mode), selected: mode == access,
                              icon: accessIcon(mode)) {
                        pick { settings.saveAccess(state, mode) }
                    }
                }
            }
            if let problem = settings.failure {
                SheetNote(text: problem, tone: .danger)
            } else if let error = catalog?.failure {
                SheetNote(text: error.reason, tone: .danger)
            } else if catalog != nil && selection != nil && model == nil {
                SheetNote(text: "The saved model is unavailable. Choose another model.", tone: .warning)
            }
        }
    }

    private func toggle(_ section: ThreadSetting) {
        query = ""
        withAnimation(reduceMotion ? nil : .easeOut(duration: 0.2)) { open = open == section ? nil : section }
    }

    /// A pick saves at once and folds its row.
    private func pick(_ save: () -> Void) {
        save()
        withAnimation(reduceMotion ? nil : .easeOut(duration: 0.18)) { open = nil }
    }

    @ViewBuilder private func modelChoices(_ catalog: MobileModels?) -> some View {
        if let catalog {
            if let error = catalog.failure {
                SheetNote(text: error.reason, tone: .danger)
            } else if !catalog.canSetModel {
                SheetNote(text: "Update Mousse on this computer to change the model.")
            } else {
                SearchField(label: "Search models", text: $query)
                    .padding(.horizontal, MousseTokens.space2).padding(.vertical, MousseTokens.space1)
                let list = modelList(catalog.choices)
                if let listHeight {
                    ScrollView { list }.frame(height: min(listHeight, estimatedHeight(catalog.choices)))
                } else {
                    list
                }
            }
        } else {
            SkeletonRows(count: 3, leading: false).padding(.horizontal, MousseTokens.space4)
                .accessibilityLabel("Loading models")
        }
    }

    private func visible(_ choices: [MobileModel]) -> [MobileModel] {
        let trimmed = query.trimmingCharacters(in: .whitespaces)
        return choices.filter {
            trimmed.isEmpty || ($0.providerLabel + " " + $0.label + " " + $0.id).localizedCaseInsensitiveContains(trimmed)
        }
    }

    private func recents(_ shown: [MobileModel]) -> [MobileModel] {
        guard query.trimmingCharacters(in: .whitespaces).isEmpty else { return [] }
        let byKey = Dictionary(shown.map { (modelKey($0), $0) }, uniquingKeysWith: { first, _ in first })
        return settings.recentKeys.compactMap { byKey[$0] }
    }

    /// About how tall the list's rows are, so a short list isn't held at the full height.
    private func estimatedHeight(_ choices: [MobileModel]) -> CGFloat {
        let shown = visible(choices)
        let recent = recents(shown)
        let groups = Set(shown.map(\.providerLabel)).count + (recent.isEmpty ? 0 : 1)
        let rows = shown.count + recent.count
        return shown.isEmpty ? 56 : CGFloat(rows) * 52 + CGFloat(groups) * 34 + 8
    }

    @ViewBuilder private func modelList(_ choices: [MobileModel]) -> some View {
        let shown = visible(choices)
        let recent = recents(shown)
        let groups = Dictionary(grouping: shown, by: \.providerLabel)
        let selection = settings.selection(state)
        let selectedKey = settings.model(state).map(modelKey)
        LazyVStack(alignment: .leading, spacing: 0) {
            if !recent.isEmpty {
                label("Recent", icon: MousseIcons.recent)
                rows(recent, section: "recent", selectedKey: selectedKey, selection: selection) { $0.providerLabel }
            }
            // Each provider's mark over its models, as desktop's picker: by instance, so a second account keeps its logo.
            ForEach(groups.keys.sorted(), id: \.self) { name in
                let models = groups[name] ?? []
                label(name, icon: models.first.map { providerIcon($0.instance ?? $0.provider) })
                let duplicates = Dictionary(grouping: models, by: \.label)
                rows(models, section: name, selectedKey: selectedKey, selection: selection) {
                    (duplicates[$0.label]?.count ?? 0) > 1 ? $0.instance : nil
                }
            }
            if shown.isEmpty {
                SheetNote(text: query.trimmingCharacters(in: .whitespaces).isEmpty ? "No models available" : "No matching models")
            }
        }
    }

    private func label(_ text: String, icon: MousseIcon?) -> some View {
        SectionLabel(text: text, icon: icon)
            .padding(.leading, MousseTokens.space4).padding(.top, MousseTokens.space3).padding(.bottom, 6)
    }

    /// One section's rows. Ids are the section and the model, unique across the list: a lazy stack draws only one of the
    /// rows that share an id.
    private func rows(_ models: [MobileModel], section: String, selectedKey: String?, selection: MobileModelSelection?,
                      detail: @escaping (MobileModel) -> String?) -> some View {
        ForEach(models.map { (section + "\u{1f}" + modelKey($0), $0) }, id: \.0) { _, item in
            let selected = selectedKey == modelKey(item)
            ChoiceRow(title: item.label, detail: detail(item), selected: selected,
                      icon: providerIcon(item.instance ?? item.provider, model: item.id)) {
                pick { settings.saveModel(state, item, effort: selected ? selection?.effort : nil) }
            }
            .accessibilityLabel(item.label + ", " + item.providerLabel)
        }
    }
}

/// One collapsible row: icon, name, the current value and a chevron; its choices open under it on the same surface.
private struct SettingRow<Choices: View>: View {
    let section: ThreadSetting
    let value: String
    let icon: MousseIcon
    let tint: Color
    let open: Bool
    let enabled: Bool
    let toggle: (ThreadSetting) -> Void
    @ViewBuilder let choices: () -> Choices

    var body: some View {
        VStack(spacing: 0) {
            Button { toggle(section) } label: {
                HStack(spacing: MousseTokens.space3) {
                    IconView(icon: icon, size: 19, color: tint).frame(width: 28, height: 28)
                    Text(section.rawValue).font(MousseType.body).foregroundStyle(MousseColor.text)
                    Text(value).font(MousseType.callout).foregroundStyle(MousseColor.textSecondary).lineLimit(1)
                        .frame(maxWidth: .infinity, alignment: .trailing)
                    IconView(icon: MousseIcons.chevronDown, size: 15, color: MousseColor.textMuted)
                        .rotationEffect(.degrees(open ? 180 : 0))
                }
                .padding(.horizontal, MousseTokens.space3)
                .frame(minHeight: 52)
                .contentShape(Rectangle())
                .opacity(enabled ? 1 : 0.5)
            }
            .buttonStyle(.plain)
            .disabled(!enabled)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("\(section.rawValue), \(value)")
            .accessibilityValue(open ? "Open" : "Closed")
            .accessibilityHint(open ? "Closes the choices" : "Shows the choices")
            .accessibilityAddTraits(.isButton)
            if open {
                VStack(alignment: .leading, spacing: 0) { choices() }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.bottom, MousseTokens.space2)
                    .transition(.opacity)
            }
        }
        .clipped()
    }
}

private func modelKey(_ model: MobileModel) -> String {
    [model.provider, model.instance ?? "", model.id].joined(separator: "\u{1f}")
}

func accessLabel(_ mode: String) -> String {
    switch mode {
    case "ask": return "Ask"
    case "accept_edits": return "Accept edits"
    case "auto": return "Auto"
    case "full": return "Full access"
    default: return mode
    }
}

private func accessDescription(_ mode: String) -> String {
    switch mode {
    case "ask": return "Ask before making changes."
    case "accept_edits": return "Allow edits. Ask for other actions."
    case "auto": return "The agent handles routine approvals."
    default: return "Allow the agent to act without asking."
    }
}
