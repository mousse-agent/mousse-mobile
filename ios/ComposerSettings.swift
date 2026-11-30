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
                settingButton(.model, modelName, icon: MousseIcons.sparkle, tint: MousseColor.accentText)
                    .layoutPriority(-1)
                if showEffort {
                    settingButton(.effort, selection?.effort.map { $0.capitalized }).fixedSize()
                }
                settingButton(.access, access.map(accessLabel), shown: access.map(shortAccessLabel),
                              icon: MousseIcons.shield, tint: access == "full" ? MousseColor.warning : MousseColor.textSecondary)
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
                            note(error.reason, color: MousseColor.danger)
                        } else if let catalog {
                            switch picker {
                            case .model:
                                if catalog.canSetModel { modelRows(catalog.choices) }
                                else { note("Update Mousse on this computer to change models.") }
                            case .effort:
                                if !catalog.canSetModel {
                                    note("Update Mousse on this computer to change effort.")
                                } else if let model, !model.efforts.isEmpty {
                                    ChoiceRow(title: "Default", selected: selection?.effort == nil) { saveModel(model, effort: nil) }
                                    ForEach(model.efforts, id: \.self) { effort in
                                        ChoiceRow(title: effort.capitalized, selected: selection?.effort == effort) { saveModel(model, effort: effort) }
                                    }
                                } else {
                                    note("This model has no effort choices.")
                                }
                            case .access:
                                if catalog.accessChoices.isEmpty {
                                    note("Access settings are unavailable on this computer.")
                                }
                                ForEach(catalog.accessChoices, id: \.self) { mode in
                                    ChoiceRow(title: accessLabel(mode), detail: accessDescription(mode), selected: mode == access) { saveAccess(mode) }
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
    private func note(_ text: String, color: Color = MousseColor.textSecondary) -> some View {
        Text(text).font(MousseType.callout).foregroundStyle(color)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, MousseTokens.space5).padding(.vertical, MousseTokens.space3)
    }

    private func sheetLabel(_ text: String) -> some View {
        SectionLabel(text: text).padding(.leading, MousseTokens.space4).padding(.top, MousseTokens.space4).padding(.bottom, 6)
    }

    @ViewBuilder private func modelRows(_ choices: [MobileModel]) -> some View {
        let visible = choices.filter {
            query.isEmpty || ($0.providerLabel + " " + $0.label + " " + $0.id).localizedCaseInsensitiveContains(query)
        }
        let byKey = Dictionary(visible.map { (modelKey($0), $0) }, uniquingKeysWith: { first, _ in first })
        let recents = query.isEmpty ? (UserDefaults.standard.stringArray(forKey: recentKey) ?? []).compactMap { byKey[$0] } : []
        let groups = Dictionary(grouping: visible, by: { $0.providerLabel })
        HStack(spacing: 8) {
            IconView(icon: MousseIcons.search, size: 17, color: MousseColor.textMuted)
            TextField("Search models", text: $query)
                .font(MousseType.body).foregroundStyle(MousseColor.text).tint(MousseColor.accent)
                .accessibilityLabel("Search models")
        }
        .padding(.horizontal, 12)
        .frame(minHeight: 44)
        .background(MousseColor.pressed, in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
        .padding(.horizontal, MousseTokens.space4).padding(.bottom, MousseTokens.space2)
        if !recents.isEmpty {
            sheetLabel("Recent")
            rows(recents, showProvider: true)
        }
        ForEach(groups.keys.sorted(), id: \.self) { name in
            sheetLabel(name)
            rows(groups[name] ?? [])
        }
        if visible.isEmpty { note(query.isEmpty ? "No models available" : "No matching models") }
    }

    private func rows(_ choices: [MobileModel], showProvider: Bool = false) -> some View {
        let duplicates = Dictionary(grouping: choices, by: \.label)
        return ForEach(Array(choices.enumerated()), id: \.offset) { _, item in
            let selected = modelKey(item) == model.map(modelKey)
            let detail = (duplicates[item.label]?.count ?? 0) > 1 ? item.instance : showProvider ? item.providerLabel : nil
            ChoiceRow(title: item.label, detail: detail, selected: selected) {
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
