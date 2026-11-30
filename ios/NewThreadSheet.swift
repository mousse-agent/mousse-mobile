import SwiftUI

/// Desktop's new-thread choice on a phone: pick a project on this computer (or none) and the thread opens.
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
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 2) {
                    SectionLabel(text: "Run on " + computerName)
                        .padding(.leading, MousseTokens.space4).padding(.top, MousseTokens.space2).padding(.bottom, 6)
                    Group {
                        if let failure { note(failure.reason) }
                        if let choices {
                            if let failure = choices.failure {
                                note(failure.reason)
                            } else {
                                ChoiceRow(title: "No project", icon: MousseIcons.chat) { create(nil) }
                                ForEach(choices.projects, id: \.id) { project in
                                    ChoiceRow(title: project.name, icon: MousseIcons.folder) { create(project.id) }
                                }
                            }
                        } else {
                            SkeletonRows(count: 4, leading: false).padding(.horizontal, MousseTokens.space5)
                                .accessibilityLabel("Loading projects…")
                        }
                        if creating {
                            HStack(spacing: 10) {
                                Spinner(size: 16, color: MousseColor.accent)
                                Text("Creating thread…").font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
                            }
                            .padding(.horizontal, MousseTokens.space5).padding(.vertical, MousseTokens.space3)
                        }
                    }
                    .disabled(creating || failure?.kind == .mayHaveHappened)
                }
                .padding(.vertical, MousseTokens.space2)
            }
            .mousseSheetSurface()
            .navigationTitle("New thread")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .navigationBarTrailing) {
                    Button("Close") { dismiss() }.font(MousseType.subhead).foregroundStyle(MousseColor.accentText).disabled(creating)
                }
            }
        }
        .navigationViewStyle(.stack)
        .interactiveDismissDisabled(creating)
        .task { choices = await start.projects() }
    }

    /// A quiet line inside the sheet: a refusal or a failure.
    private func note(_ text: String) -> some View {
        Text(text).font(MousseType.callout).foregroundStyle(MousseColor.danger)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, MousseTokens.space5).padding(.vertical, MousseTokens.space3)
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
