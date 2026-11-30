import SwiftUI

struct NewThreadSheet: View {
    let start: MobileThreadStart
    let computerName: String
    let opened: (MobileThreadRow) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var choices: MobileProjectChoices?
    @State private var failure: MobileActionFailure?
    @State private var creating = false

    var body: some View {
        NavigationView {
            List {
                Section("Run on " + computerName) {
                    if let failure { Text(failure.reason).foregroundStyle(.secondary) }
                    if let choices {
                        if let failure = choices.failure {
                            Text(failure.reason).foregroundStyle(.secondary)
                        } else {
                            Button("No project") { create(nil) }
                            ForEach(choices.projects, id: \.id) { project in
                                Button(project.name) { create(project.id) }
                            }
                        }
                    } else {
                        ProgressView("Loading projects…")
                    }
                    if creating { ProgressView("Creating thread…") }
                }
                .disabled(creating || failure?.kind == .mayHaveHappened)
            }
            .mousseList()
            .navigationTitle("New thread")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { Button("Close") { dismiss() }.disabled(creating) }
        }
        .navigationViewStyle(.stack)
        .interactiveDismissDisabled(creating)
        .task { choices = await start.projects() }
    }

    private func create(_ project: String?) {
        guard !creating else { return }
        creating = true
        failure = nil
        Task {
            let result = await start.create(project: project)
            creating = false
            if let thread = result.thread { opened(thread) }
            else { failure = result.failure }
        }
    }
}
