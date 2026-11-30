import SwiftUI

/// The thread's open questions and approvals, as cards above the composer.
struct ThreadRequests: View {
    let controls: MobileThreadActions
    let state: MobileConversation
    @State private var busy = false
    @State private var failure: String?

    var body: some View {
        VStack(alignment: .leading, spacing: MousseTokens.space3) {
            if let failure { Text(failure).font(MousseType.footnote).foregroundStyle(MousseColor.danger) }
            ForEach(state.requests, id: \.id) { request in
                ThreadRequestCard(request: request, busy: busy) { answer in
                    perform { await controls.answer(request: request.id, selections: answer) }
                }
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

/// Desktop's question card. An approval shows exactly what it allows, and its choices are equal, neutral buttons in the
/// order the computer sent them, none chosen in advance.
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
        let tone: Tone = request.approval ? .warning : .needsYou
        VStack(alignment: .leading, spacing: MousseTokens.space3) {
            HStack(spacing: 8) {
                IconView(icon: request.approval ? MousseIcons.shield : MousseIcons.question, size: 18, color: tone.color)
                Text(request.approval ? "Approval requested" : "Question").font(MousseType.subhead).foregroundStyle(tone.color)
            }
            .accessibilityAddTraits(.isHeader)
            ForEach(request.questions, id: \.id) { question in
                let lines = question.prompt.trimmingCharacters(in: .whitespacesAndNewlines).components(separatedBy: "\n")
                let rest = lines.dropFirst().joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
                Text(lines.first ?? "").font(MousseType.bodyStrong).foregroundStyle(MousseColor.text).textSelection(.enabled)
                if !rest.isEmpty {
                    if request.approval {
                        Text(rest).font(MousseType.code).foregroundStyle(MousseColor.text).textSelection(.enabled)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(12)
                            .background(MousseColor.sunken, in: RoundedRectangle(cornerRadius: MousseTokens.radiusCode, style: .continuous))
                    } else {
                        Text(rest).font(MousseType.callout).foregroundStyle(MousseColor.textSecondary).textSelection(.enabled)
                    }
                }
                if request.approval && request.questions.count == 1 {
                    HStack(spacing: MousseTokens.space2) {
                        ForEach(question.options, id: \.id) { option in
                            Button(option.label) { submit([question.id: [option.id]]) }
                                .buttonStyle(MousseButtonStyle(kind: .neutral, full: true))
                        }
                    }
                } else {
                    VStack(spacing: 2) {
                        ForEach(question.options, id: \.id) { option in
                            let chosen = selected[question.id, default: []].contains(option.id)
                            Button {
                                if question.multiple {
                                    if chosen { selected[question.id]?.removeAll { $0 == option.id } }
                                    else { selected[question.id, default: []].append(option.id) }
                                } else {
                                    selected[question.id] = [option.id]
                                    custom[question.id] = ""
                                }
                            } label: {
                                OptionRow(label: option.label, chosen: chosen, multiple: question.multiple)
                            }
                            .buttonStyle(.plain)
                            .accessibilityAddTraits(chosen ? .isSelected : [])
                        }
                    }
                }
                if !request.approval {
                    MousseField(label: "Or reply in your own words") {
                        TextField("", text: Binding(
                            get: { custom[question.id, default: ""] },
                            set: { custom[question.id] = $0 }
                        ))
                    }
                }
            }
            ForEach(Array(request.notes.enumerated()), id: \.offset) { _, note in
                Text(note).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
            }
            if !request.approval || request.questions.count > 1 {
                Button("Submit answers") { submit(answers) }
                    .buttonStyle(MousseButtonStyle(kind: .primary, full: true))
                    .disabled(answers.values.contains(where: \.isEmpty))
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .litCard()
        .disabled(busy)
    }
}

/// A choice row with desktop's 18pt radio or checkbox; selection is specular.css's band of light, never pre-set.
private struct OptionRow: View {
    let label: String
    let chosen: Bool
    let multiple: Bool

    var body: some View {
        HStack(spacing: 12) {
            ZStack {
                if multiple {
                    RoundedRectangle(cornerRadius: 4).fill(chosen ? MousseColor.accentDeep : .clear)
                    RoundedRectangle(cornerRadius: 4).stroke(chosen ? MousseColor.accentDeep : MousseColor.textSecondary.opacity(0.6), lineWidth: 1.5)
                    if chosen { IconView(icon: MousseIcons.check, size: 13, color: .white, weight: 2.6) }
                } else {
                    Circle().fill(chosen ? MousseColor.accentDeep : .clear)
                    Circle().stroke(chosen ? MousseColor.accentDeep : MousseColor.textSecondary.opacity(0.6), lineWidth: 1.5)
                    if chosen { Circle().fill(.white).frame(width: 7, height: 7) }
                }
            }
            .frame(width: 18, height: 18)
            Text(label).font(MousseType.callout).foregroundStyle(MousseColor.text)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 10)
        .frame(minHeight: 44)
        .selectedBand(RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous), chosen)
        .contentShape(Rectangle())
    }
}
