import SwiftUI

/// No project: a thread that runs on a computer outside any project.
private let noProject = ""

/**
 * Starting a thread from home: the project first (recent first, searchable), then where it runs only when two or more
 * connected computers have it. The core picks the default: the computer last used for that project, else the one with
 * its newest thread. The thread then opens, with the model, effort and access controls in its composer.
 */
struct NewThreadFlow: View {
    @ObservedObject var model: HomeModel
    var startProject: String? = nil
    let dismiss: () -> Void
    let opened: (_ computer: String, _ thread: MobileThreadRow) -> Void
    @State private var query = ""
    @State private var chosen: String?
    @State private var creating: MobileProjectPlace?
    @State private var failure: String?
    @State private var begun = false

    init(model: HomeModel, startProject: String? = nil, dismiss: @escaping () -> Void,
         opened: @escaping (_ computer: String, _ thread: MobileThreadRow) -> Void) {
        self.model = model
        self.startProject = startProject
        self.dismiss = dismiss
        self.opened = opened
        // Opened for a project (a thread's own, or a route): ask where only when two or more connected computers have it.
        _chosen = State(initialValue: startProject.flatMap { key in
            Self.places(of: key, in: model.view).filter(\.available).count > 1 ? key : nil
        })
    }

    var body: some View {
        NavigationView {
            Group {
                if let step = chosen { places(step) } else { projects }
            }
            .mousseSheetSurface()
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .navigationBarTrailing) {
                    Button("Close", action: dismiss).font(MousseType.subhead).foregroundStyle(MousseColor.accentText)
                        .disabled(creating != nil)
                }
            }
        }
        .navigationViewStyle(.stack)
        .interactiveDismissDisabled(creating != nil)
        .onAppear {
            // With one such computer it starts there at once, as picking the project does; with none it says so.
            guard !begun else { return }
            begun = true
            if let startProject, chosen == nil { pick(startProject) }
        }
    }

    private var several: Bool { model.view.computers.count > 1 }

    private var projects: some View {
        let view = model.view
        let needle = query.trimmingCharacters(in: .whitespaces).lowercased()
        let projects = view.projects.filter { needle.isEmpty || $0.name.lowercased().contains(needle) }
        return ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                SearchField(label: "Search projects", text: $query)
                    .padding(.horizontal, MousseTokens.space4).padding(.top, MousseTokens.space2).padding(.bottom, MousseTokens.space1)
                if let failure { SheetNote(text: failure, tone: .danger) }
                if let creating { Starting(place: creating) }
                if needle.isEmpty {
                    PickRow(title: "No project", detail: several ? "Runs on a computer, outside any project" : nil,
                            enabled: creating == nil, onClick: { pick(noProject) }) {
                        ProjectAvatar(monogram: "", hue: nil, size: 40)
                    }
                }
                ForEach(projects, id: \.key) { project in
                    PickRow(title: project.name, detail: placesLine(project), enabled: creating == nil && project.places.contains(where: \.available),
                            onClick: { pick(project.key) }) {
                        ProjectAvatar(monogram: project.monogram, hue: Int(project.hue), size: 40)
                    }
                }
                if projects.isEmpty && !needle.isEmpty { SheetNote(text: "No project matches.") }
            }
            .padding(.bottom, MousseTokens.space4)
        }
        .navigationTitle("New thread")
    }

    private func places(_ step: String) -> some View {
        let project = model.view.projects.first { $0.key == step }
        return ScrollView {
            VStack(alignment: .leading, spacing: 2) {
                if let failure { SheetNote(text: failure, tone: .danger) }
                if let creating { Starting(place: creating) }
                ForEach(placesOf(step), id: \.computer) { place in
                    ChoiceRow(title: place.computerName,
                              detail: !place.available ? "Offline" : place.lastUsed ? "Last used" : nil,
                              selected: place.preferred, icon: MousseIcons.computer) { start(place) }
                        .disabled(!place.available || creating != nil)
                }
            }
            .padding(.vertical, MousseTokens.space2)
        }
        .navigationTitle("Where should it run?")
        .toolbar {
            ToolbarItem(placement: .principal) {
                VStack(spacing: 1) {
                    Text("Where should it run?").font(MousseType.headline).foregroundStyle(MousseColor.text).lineLimit(1)
                    Text(project?.name ?? "No project").font(MousseType.caption).foregroundStyle(MousseColor.textSecondary).lineLimit(1)
                }
                .accessibilityElement(children: .combine)
                .accessibilityAddTraits(.isHeader)
            }
            ToolbarItem(placement: .navigationBarLeading) {
                IconButton(icon: MousseIcons.back, label: "Projects", color: MousseColor.text) {
                    failure = nil
                    chosen = nil
                }
                .disabled(creating != nil)
            }
        }
    }

    private func placesOf(_ key: String) -> [MobileProjectPlace] { Self.places(of: key, in: model.view) }

    private static func places(of key: String, in view: MobileHomeView) -> [MobileProjectPlace] {
        key == noProject ? view.anywhere : view.projects.first { $0.key == key }?.places ?? []
    }

    /// Which computers have a project, said quietly; nothing when there is only one computer.
    private func placesLine(_ project: MobileHomeProject) -> String? {
        guard several else { return nil }
        return project.places.map { $0.computerName + ($0.available ? "" : " (offline)") }.joined(separator: " · ")
    }

    private func pick(_ key: String) {
        let reachable = placesOf(key).filter(\.available)
        switch reachable.count {
        case 0: failure = key == noProject ? "No computer is connected." : "No computer with this project is connected."
        case 1: start(reachable[0])
        default:
            failure = nil
            chosen = key
        }
    }

    private func start(_ place: MobileProjectPlace) {
        guard creating == nil else { return }
        creating = place
        failure = nil
        let home = model.home
        Task {
            let result = await home.startThread(computer: place.computer, projectId: place.projectId)
            creating = nil
            if let thread = result.thread {
                opened(place.computer, thread)
            } else {
                failure = result.failure?.reason ?? "Couldn’t start the thread."
            }
        }
    }
}

private struct Starting: View {
    let place: MobileProjectPlace

    var body: some View {
        HStack(spacing: MousseTokens.space2) {
            Spinner(size: 16, color: MousseColor.accent)
            Text("Starting on \(place.computerName)…").font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
        }
        .padding(.horizontal, MousseTokens.space5).padding(.vertical, MousseTokens.space2)
        .accessibilityElement(children: .combine)
    }
}

/// A choice in a picker with art on the left: a project's avatar, its name and a quiet line.
struct PickRow<Leading: View>: View {
    let title: String
    var detail: String? = nil
    var enabled = true
    let onClick: () -> Void
    @ViewBuilder let leading: () -> Leading

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous)
        Button(action: onClick) {
            HStack(spacing: MousseTokens.space3) {
                leading()
                VStack(alignment: .leading, spacing: 1) {
                    Text(title).font(MousseType.body).foregroundStyle(MousseColor.text).lineLimit(1)
                    if let detail {
                        Text(detail).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary).lineLimit(1)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, MousseTokens.space3).padding(.vertical, 8)
            .frame(minHeight: 56)
            .contentShape(shape)
        }
        .buttonStyle(PickPressStyle(shape: shape))
        .disabled(!enabled)
        .opacity(enabled ? 1 : 0.45)
        .padding(.horizontal, MousseTokens.space2)
    }
}

private struct PickPressStyle<S: Shape>: ButtonStyle {
    let shape: S

    func makeBody(configuration: Configuration) -> some View {
        configuration.label.background(shape.fill(configuration.isPressed ? MousseColor.pressed : Color.clear))
    }
}
