
import SwiftUI

struct ThreadControls: View {
    let controls: MobileThreadActions
    let state: MobileConversation
    @State private var busy = false
    @State private var failure: String?

    var body: some View {
        if let failure { Text(failure).foregroundStyle(.secondary) }
        if let run = state.runId, state.working {
            Button("Stop", role: .destructive) { perform { await controls.stopTurn(run: run) } }
                .disabled(busy)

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
        }
        .padding(MousseTokens.inset)
        .background(MousseTokens.raised, in: RoundedRectangle(cornerRadius: MousseTokens.cardRadius))
        .disabled(busy)
    }
}
