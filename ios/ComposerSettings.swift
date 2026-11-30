import SwiftUI
import UIKit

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

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: MousseTokens.gap) {
                chip(.model, model?.label ?? selection?.id)
                chip(.effort, selection?.effort.map { $0.capitalized })
                chip(.access, access.map(accessLabel))
            }
            if let failure {
                Text(failure).font(.caption).foregroundStyle(.secondary)
            } else if catalog?.failure == nil && catalog != nil && selection != nil && model == nil {
                Text("The saved model is unavailable. Choose another model.").font(.caption).foregroundStyle(.secondary)
            }
        }
        .task { await watchCatalog() }
        .sheet(item: $sheet) { picker in
            NavigationView {
                List {
                    if let error = catalog?.failure {
                        Text(error.reason)
                    } else if let catalog {
                        switch picker {
                        case .model:
                            if catalog.canSetModel { modelRows(catalog.choices) }
                            else { Text("Update Mousse on this computer to change models.") }
                        case .effort:
                            if !catalog.canSetModel {
                                Text("Update Mousse on this computer to change effort.")
                            } else if let model, !model.efforts.isEmpty {
                                Button("Default") { saveModel(model, effort: nil) }
                                ForEach(model.efforts, id: \.self) { effort in
                                    Button(effort.capitalized) { saveModel(model, effort: effort) }
                                }
                            } else {
                                Text("This model has no effort choices.")
                            }
                        case .access:
                            if catalog.accessChoices.isEmpty {
                                Text("Access settings are unavailable on this computer.")
                            }
                            ForEach(catalog.accessChoices, id: \.self) { mode in
                                Button { saveAccess(mode) } label: {
                                    VStack(alignment: .leading) {
                                        Text(accessLabel(mode))
                                        Text(accessDescription(mode)).font(.caption).foregroundStyle(.secondary)
                                    }
                                }
                            }
                        }
                    } else {
                        ProgressView("Loading settings…")
                    }
                }
                .mousseList()
                .navigationTitle(picker.rawValue)
                .navigationBarTitleDisplayMode(.inline)
                .toolbar { Button("Done") { sheet = nil } }
            }
            .navigationViewStyle(.stack)
        }
    }

    private func chip(_ picker: Picker, _ value: String?) -> some View {
        Button {
            query = ""
            sheet = picker
        } label: {
            Text(value ?? picker.rawValue).lineLimit(1)
                .font(.subheadline)
                .frame(minHeight: 44)
                .padding(.horizontal, MousseTokens.gap)
                .background(MousseTokens.bubble, in: Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(value.map { picker.rawValue + ", " + $0 } ?? picker.rawValue)
        .disabled(!available)
    }

    @ViewBuilder private func modelRows(_ choices: [MobileModel]) -> some View {
        let visible = choices.filter {
            query.isEmpty || ($0.providerLabel + " " + $0.label + " " + $0.id).localizedCaseInsensitiveContains(query)
        }
        let byKey = Dictionary(visible.map { (modelKey($0), $0) }, uniquingKeysWith: { first, _ in first })
        let recents = query.isEmpty ? (UserDefaults.standard.stringArray(forKey: recentKey) ?? []).compactMap { byKey[$0] } : []
        let groups = Dictionary(grouping: visible, by: { $0.providerLabel })
        TextField("Search models", text: $query).accessibilityLabel("Search models")
        if !recents.isEmpty {
            Section("Recent") { rows(recents, showProvider: true) }
        }
        ForEach(groups.keys.sorted(), id: \.self) { name in
            Section(name) { rows(groups[name] ?? []) }
        }
        if visible.isEmpty { Text(query.isEmpty ? "No models available" : "No matching models") }
    }

    private func rows(_ choices: [MobileModel], showProvider: Bool = false) -> some View {
        let duplicates = Dictionary(grouping: choices, by: \.label)
        return ForEach(Array(choices.enumerated()), id: \.offset) { _, item in
            Button { saveModel(item, effort: modelKey(item) == model.map(modelKey) ? selection?.effort : nil) } label: {
                HStack {
                    VStack(alignment: .leading) {
                        Text(item.label)
                        if (duplicates[item.label]?.count ?? 0) > 1, let instance = item.instance {
                            Text(instance).font(.caption).foregroundStyle(.secondary)
                        } else if showProvider {
                            Text(item.providerLabel).font(.caption).foregroundStyle(.secondary)
                        }
                    }
                    Spacer()
                    if modelKey(item) == model.map(modelKey) { Image(systemName: "checkmark") }
                }
            }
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

private func accessDescription(_ mode: String) -> String {
    switch mode {
    case "ask": return "Ask before making changes."
    case "accept_edits": return "Allow edits. Ask for other actions."
    case "auto": return "The agent handles routine approvals."
    default: return "Allow the agent to act without asking."
    }
}
