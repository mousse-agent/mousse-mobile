import SwiftUI
import UIKit

/// The thread's model, effort and access under the composer's field, as desktop's quiet footer buttons. Each opens a sheet
/// with the computer's choices; a choice saves at once.
struct ComposerSettings: View {
    let controls: MobileThreadActions
    let state: MobileConversation
    let computer: String
    let enabled: Bool
    @Binding var saving: Bool
    @State private var catalog: MobileModels?
    @State private var sheet: Picker?
    @State private var query = ""
    @State private var failure: String?

    private enum Picker: String, Identifiable {
        case model = "Model", effort = "Effort", access = "Access"
        var id: String { rawValue }
    }

    private var selection: MobileModelSelection? { state.model ?? catalog?.defaultModel }
    private var model: MobileModel? {
        guard let selection else { return nil }
        return catalog?.choices.first {
            $0.id == selection.id && (selection.instance != nil
                ? $0.instance == selection.instance : $0.provider == selection.provider)
        }
    }
    private var access: String? {
        guard let requested = state.access ?? catalog?.defaultAccess else { return nil }
        guard let choices = catalog?.accessChoices, !choices.isEmpty else { return requested }
        return choices.contains(requested) ? requested : choices.last
    }
    private var recentKey: String { "phone-model-recents." + computer }
    private var available: Bool {
        enabled && !saving && state.failure == nil && state.settingsRevision != nil
    }
    /// Effort is left out only when the model is known to have no effort choices and none is saved.
    private var showEffort: Bool {
        selection?.effort != nil || model == nil || !(model?.efforts.isEmpty ?? true)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                let modelName = model?.label ?? selection?.id
                // The provider's mark, as desktop's model button: the chosen model's provider, else the saved one's.
                let mark = providerIcon(model?.instance ?? model?.provider ?? selection?.instance ?? selection?.provider, model: selection?.id)
                settingButton(.model, modelName, icon: mark, tint: MousseColor.text)
                    .layoutPriority(-1)
                if showEffort {
                    // With none saved, the level the model runs at, as desktop's chip says it (`composer_effort` in the core).
                    settingButton(.effort, composerEffort(saved: selection?.effort, efforts: model?.efforts ?? [],
                                                          defaultEffort: model?.defaultEffort),
                                  icon: effortIcon(selection?.effort)).fixedSize()
                }
                settingButton(.access, access.map(accessLabel), shown: access.map(shortAccessLabel),
                              icon: accessIcon(access), tint: access == "full" ? MousseColor.warning : MousseColor.textSecondary)
                    .fixedSize()
                Spacer(minLength: 0)
            }
            if let failure {
                Text(failure).font(MousseType.footnote).foregroundStyle(MousseColor.danger)
                    .padding(.leading, 10).padding(.bottom, 6)
            } else if catalog?.failure == nil && catalog != nil && selection != nil && model == nil {
                Text("The saved model is unavailable. Choose another model.").font(MousseType.footnote)
                    .foregroundStyle(MousseColor.warning).padding(.leading, 10).padding(.bottom, 6)
            }
        }
        .task { await watchCatalog() }
        .sheet(item: $sheet) { picker in
            NavigationView {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 2) {
                        if let error = catalog?.failure {
                            note(error.reason, tone: .danger)
                        } else if let catalog {
                            switch picker {
                            case .model:
                                if catalog.canSetModel { modelRows(catalog.choices) }
                                else { note("Update Mousse on this computer to change models.") }
                            case .effort:
                                if !catalog.canSetModel {
                                    note("Update Mousse on this computer to change effort.")
                                } else if let model, !model.efforts.isEmpty {
                                    ChoiceRow(title: "Default", selected: selection?.effort == nil, icon: effortIcon(nil)) { saveModel(model, effort: nil) }
                                    ForEach(model.efforts, id: \.self) { effort in
                                        ChoiceRow(title: effort.capitalized, selected: selection?.effort == effort, icon: effortIcon(effort)) {
                                            saveModel(model, effort: effort)
                                        }
                                    }
                                } else {
                                    note("This model has no effort choices.")
                                }
                            case .access:
                                if catalog.accessChoices.isEmpty {
                                    note("Access settings are unavailable on this computer.")
                                }
                                ForEach(catalog.accessChoices, id: \.self) { mode in
                                    ChoiceRow(title: accessLabel(mode), detail: accessDescription(mode), selected: mode == access,
                                              icon: accessIcon(mode)) { saveAccess(mode) }
                                }
                            }
                        } else {
                            SkeletonRows(count: 4, leading: false).padding(.horizontal, MousseTokens.space5)
                                .accessibilityLabel("Loading settings…")
                        }
                    }
                    .padding(.vertical, MousseTokens.space2)
                }
                .mousseSheetSurface()
                .navigationTitle(picker.rawValue)
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .navigationBarTrailing) {
                        Button("Done") { sheet = nil }.font(MousseType.subhead).foregroundStyle(MousseColor.accentText)
                    }
                }
            }
            .navigationViewStyle(.stack)
        }
    }

    private func settingButton(_ picker: Picker, _ value: String?, shown: String? = nil, icon: MousseIcon? = nil,
                               tint: Color = MousseColor.textSecondary) -> some View {
        Button {
            query = ""
            sheet = picker
        } label: {
            HStack(spacing: 5) {
                if let icon { IconView(icon: icon, size: 15, color: tint) }
                Text(shown ?? value ?? picker.rawValue).lineLimit(1)
                    .font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                IconView(icon: MousseIcons.chevronDown, size: 13, color: MousseColor.textMuted)
            }
            .padding(.horizontal, 8)
            .frame(minHeight: 44)
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(value.map { picker.rawValue + ", " + $0 } ?? picker.rawValue)
        .disabled(!available)
        .opacity(available ? 1 : 0.5)
    }

    /// A quiet line inside a sheet: a note, an empty result, or a refusal.
    private func note(_ text: String, tone: Tone = .neutral) -> some View {
        SheetNote(text: text, tone: tone)
    }

    private func sheetLabel(_ text: String, icon: MousseIcon? = nil) -> some View {
        SectionLabel(text: text, icon: icon).padding(.leading, MousseTokens.space4).padding(.top, MousseTokens.space4).padding(.bottom, 6)
    }

    @ViewBuilder private func modelRows(_ choices: [MobileModel]) -> some View {
        let visible = choices.filter {
            query.isEmpty || ($0.providerLabel + " " + $0.label + " " + $0.id).localizedCaseInsensitiveContains(query)
        }
        let byKey = Dictionary(visible.map { (modelKey($0), $0) }, uniquingKeysWith: { first, _ in first })
        let recents = query.isEmpty ? (UserDefaults.standard.stringArray(forKey: recentKey) ?? []).compactMap { byKey[$0] } : []
        let groups = Dictionary(grouping: visible, by: { $0.providerLabel })
        SearchField(label: "Search models", text: $query)
            .padding(.horizontal, MousseTokens.space4).padding(.bottom, MousseTokens.space2)
        if !recents.isEmpty {
            sheetLabel("Recent", icon: MousseIcons.recent)
            rows(recents, section: "recent", showProvider: true)
        }
        // Each provider's mark over its models, as desktop's picker: by instance, so a second account keeps its logo.
        ForEach(groups.keys.sorted(), id: \.self) { name in
            sheetLabel(name, icon: groups[name]?.first.map { providerIcon($0.instance ?? $0.provider) })
            rows(groups[name] ?? [], section: name)
        }
        if visible.isEmpty { note(query.isEmpty ? "No models available" : "No matching models") }
    }

    /// One section's rows. Ids are the section and the model, unique across the sheet: a lazy stack draws only one of
    /// the rows that share an id, and offsets repeat in every section.
    private func rows(_ choices: [MobileModel], section: String, showProvider: Bool = false) -> some View {
        let duplicates = Dictionary(grouping: choices, by: \.label)
        return ForEach(choices.map { (section + "\u{1f}" + modelKey($0), $0) }, id: \.0) { _, item in
            let selected = modelKey(item) == model.map(modelKey)
            let detail = (duplicates[item.label]?.count ?? 0) > 1 ? item.instance : showProvider ? item.providerLabel : nil
            ChoiceRow(title: item.label, detail: detail, selected: selected, icon: providerIcon(item.instance ?? item.provider, model: item.id)) {
                saveModel(item, effort: selected ? selection?.effort : nil)
            }
            .accessibilityLabel(item.label + ", " + item.providerLabel)
        }
    }

    private func modelKey(_ model: MobileModel) -> String {
        [model.provider, model.instance ?? "", model.id].joined(separator: "\u{1f}")
    }

    private func saveModel(_ model: MobileModel, effort: String?) {
        guard available, let revision = state.settingsRevision else { return }
        save {
            if let error = await controls.setModel(model: model, effort: effort, revision: revision) { return error }
            let key = modelKey(model)
            let previous = UserDefaults.standard.stringArray(forKey: recentKey) ?? []
            UserDefaults.standard.set(Array(([key] + previous.filter { $0 != key }).prefix(5)), forKey: recentKey)
            return nil
        }
    }

    private func saveAccess(_ mode: String) {
        guard available, let revision = state.settingsRevision else { return }
        save { await controls.setAccess(mode: mode, revision: revision) }
    }

    private func save(action: @escaping () async -> MobileActionFailure?) {
        sheet = nil
        saving = true
        failure = nil
        Task { @MainActor in
            if let error = await action() { failure = error.reason }
            else { UISelectionFeedbackGenerator().selectionChanged() }
            saving = false
        }
    }

    private func watchCatalog() async {
        do {
            let watcher = try controls.watchCatalog()
            await withTaskCancellationHandler {
                defer { watcher.stop() }
                var next = watcher.current()
                var needsRefresh = true
                while !Task.isCancelled {
                    if next.loaded && next.failure == nil && (needsRefresh || catalog?.revision != next.modelRevision) {
                        catalog = await controls.models(revision: next.modelRevision)
                        needsRefresh = false
                    } else if next.failure != nil {
                        needsRefresh = true
                    }
                    next = await watcher.next(after: next.revision)
                }
            } onCancel: { watcher.stop() }
        } catch {
            failure = "Couldn’t load settings."
        }
    }
}

private func accessLabel(_ mode: String) -> String {
    switch mode {
    case "ask": return "Ask"
    case "accept_edits": return "Accept edits"
    case "auto": return "Auto"
    case "full": return "Full access"
    default: return mode
    }
}

/// The footer's short form, as on Android.
private func shortAccessLabel(_ mode: String) -> String {
    switch mode {
    case "accept_edits": return "Edits"
    case "full": return "Full"
    default: return accessLabel(mode)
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
