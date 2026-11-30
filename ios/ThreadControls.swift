
import SwiftUI

struct ThreadControls: View {
    let controls: MobileThreadActions
    let state: MobileConversation
    @State private var busy = false
    @State private var failure: String?
    @State private var guidance = ""
    @State private var picking = false
    @State private var models: MobileModels?

    var body: some View {
        if let failure { Text(failure).foregroundStyle(.secondary) }
        if let run = state.runId, state.working {
            Button("Stop", role: .destructive) { perform { await controls.stopTurn(run: run) } }
                .disabled(busy)
            TextField("Steer", text: $guidance)
                .onChange(of: run) { _ in guidance = "" }
            Button("Steer") {
                let text = guidance
                perform {
                    let result = await controls.steer(run: run, text: text)
                    if result == nil { guidance = "" }
                    return result
                }
            }.disabled(busy || guidance.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        }
        Button(state.modelId.map { "Model: \($0)" } ?? "Choose model") { picking = true }
            .disabled(busy || state.failure != nil || !state.loaded)
            .sheet(isPresented: $picking, onDismiss: { models = nil }) {
                NavigationView {
                    List {
                        if let models {
                            if let failure = models.failure {
                                Text(failure.reason)
                            } else if models.choices.isEmpty {
                                Text("No models available")
                            }
                            ForEach(Array(models.choices.enumerated()), id: \.offset) { _, model in
                                Button(model.label) {
                                    let revision = state.settingsRevision
                                    picking = false
                                    perform { await controls.setModel(model: model, revision: revision) }
                                }
                            }
                        } else {
                            ProgressView("Loading models…")
                        }
                    }.navigationTitle("Choose model")
                }.task { await watchModels() }
            }
        ForEach(state.requests, id: \.id) { request in
            ThreadRequestCard(request: request, busy: busy) { answer in
                perform { await controls.answer(request: request.id, selections: answer) }
            }
        }
    }

    private func perform(_ action: @escaping () async -> MobileActionFailure?) {
        guard !busy else { return }
        busy = true
        failure = nil
        Task { @MainActor in
            failure = await action()?.reason
            busy = false
        }
    }

    private func watchModels() async {
        do {
            let catalog = try controls.watchCatalog()
            defer { catalog.stop() }
            await withTaskCancellationHandler {
                var next = catalog.current()
                var refresh = true
                while !Task.isCancelled {
                    if let failure = next.failure {
                        models = MobileModels(revision: nil, choices: [], failure: MobileActionFailure(
                            kind: failure, reason: next.reason ?? failure.label
                        ))
                        refresh = true
                    } else if next.loaded && (refresh || models?.revision != next.modelRevision) {
                        models = await controls.models(revision: next.modelRevision)
                        refresh = false
                    }
                    next = await catalog.next(after: next.revision)
                }
            } onCancel: { catalog.stop() }
        } catch {
            failure = "Couldn’t load models."
        }
    }
}

private struct ThreadRequestCard: View {
    let request: MobileRequest
    let busy: Bool
    let submit: ([String: [String]]) -> Void
    @State private var selected: [String: [String]] = [:]
    @State private var custom: [String: String] = [:]

    private var answers: [String: [String]] {
        Dictionary(uniqueKeysWithValues: request.questions.map { question in
            let choices = selected[question.id, default: []]
            let text = custom[question.id, default: ""].trimmingCharacters(in: .whitespacesAndNewlines)
            return (question.id, text.isEmpty ? choices : (question.multiple ? choices + [text] : [text]))
        })
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if request.approval { Text("Approval requested").font(.headline) }
            ForEach(request.questions, id: \.id) { question in
                Text(question.prompt).textSelection(.enabled)
                ForEach(question.options, id: \.id) { option in
                    let chosen = selected[question.id, default: []].contains(option.id)
                    Button {
                        if request.approval && request.questions.count == 1 {
                            submit([question.id: [option.id]])
                        } else if question.multiple {
                            if chosen { selected[question.id]?.removeAll { $0 == option.id } }
                            else { selected[question.id, default: []].append(option.id) }
                        } else {
                            selected[question.id] = [option.id]
                            custom[question.id] = ""
                        }
                    } label: {
                        Label(option.label, systemImage: chosen ? "checkmark.circle.fill" : "circle")
                    }
                    .buttonStyle(.bordered)
                }
                if !request.approval {
                    TextField("Or reply in your own words", text: Binding(
                        get: { custom[question.id, default: ""] },
                        set: { custom[question.id] = $0 }
                    ))
                }
            }
            ForEach(Array(request.notes.enumerated()), id: \.offset) { _, note in
                Text(note).foregroundStyle(.secondary)
            }
            if !request.approval || request.questions.count > 1 {
                Button("Submit answers") { submit(answers) }
                    .buttonStyle(.bordered)
                    .disabled(answers.values.contains(where: \.isEmpty))
            }
        }.disabled(busy)
    }
}
