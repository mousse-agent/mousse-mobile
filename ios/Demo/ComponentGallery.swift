import SwiftUI

/// Debug-only: every component of the UI library (ios/MousseUI) in its states, grouped by section, on demo route
/// `components` (docs/agent-ui-loop.md). `components/<section>` shows one section; `components/sheet` also opens the
/// sheet. Nothing here talks to the core.
struct ComponentGallery: View {
    private struct Part: Identifiable {
        let id: String
        let title: String
    }

    private static let parts = [
        Part(id: "buttons", title: "Buttons"), Part(id: "icons", title: "Icon buttons and icons"),
        Part(id: "fields", title: "Text and search fields"), Part(id: "status", title: "Status chips and marks"),
        Part(id: "lists", title: "Lists"), Part(id: "states", title: "States and loading"),
        Part(id: "progress", title: "Progress"), Part(id: "surfaces", title: "Lit surfaces"),
        Part(id: "sheet", title: "Sheet"), Part(id: "faces", title: "Bot faces"), Part(id: "type", title: "Type"),
    ]
    private static let faceStates = ["idle", "working", "needs_you", "stuck", "paused", "happy"]
    private static let mousse = FaceLook(appearance: #"{"kind":"mousse","colour":"purple","accessory":"headphones","eyeColour":"white"}"#, state: "idle")
    private static let mouse = FaceLook(appearance: #"{"kind":"mouse","colour":"teal","accessory":"glasses"}"#, state: "idle")

    let section: String?
    @State private var sheetOpen: Bool
    @State private var empty = ""
    @State private var filled = "Studio Mac"
    @State private var search = ""
    @State private var searching = "bots"
    @State private var choice = "Fast"

    init(section: String?) {
        self.section = section
        _sheetOpen = State(initialValue: section == "sheet")
    }

    var body: some View {
        let shown = Self.parts.filter { section == nil || $0.id == section }
        NavigationView {
            List {
                ForEach(shown.isEmpty ? Self.parts : shown) { part in
                    Section {
                        content(part.id)
                    } header: {
                        SectionLabel(text: part.title)
                    }
                }
            }
            .listStyle(.insetGrouped)
            .mousseList()
            .navigationTitle("Components")
        }
        .navigationViewStyle(.stack)
        .sheet(isPresented: $sheetOpen) { sheet }
    }

    @ViewBuilder private func content(_ id: String) -> some View {
        switch id {
        case "buttons": buttons
        case "icons": icons
        case "fields": fields
        case "status": statuses
        case "lists": lists
        case "states": states
        case "progress": progress
        case "surfaces": surfaces
        case "sheet":
            Button { sheetOpen = true } label: {
                HStack(spacing: 8) {
                    IconView(icon: MousseIcons.more, size: 18, color: MousseColor.text)
                    Text("Show sheet")
                }
            }
            .buttonStyle(MousseButtonStyle())
            .plainRow()
        case "faces": faces
        case "type": typeScale
        default: EmptyView()
        }
    }

    private func caption(_ text: String) -> some View {
        Text(text).font(MousseType.caption).foregroundStyle(MousseColor.textMuted).lineLimit(1)
    }

    private var buttons: some View {
        let kinds: [(ButtonKind, String)] = [(.primary, "Primary"), (.neutral, "Neutral"), (.quiet, "Quiet"), (.danger, "Danger")]
        return VStack(spacing: MousseTokens.space2) {
            ForEach(kinds.indices, id: \.self) { index in
                HStack(spacing: MousseTokens.space2) {
                    Button(kinds[index].1) {}.buttonStyle(MousseButtonStyle(kind: kinds[index].0, full: true))
                    Button("\(kinds[index].1), disabled") {}.buttonStyle(MousseButtonStyle(kind: kinds[index].0, full: true)).disabled(true)
                }
            }
            Button {} label: {
                HStack(spacing: 8) {
                    IconView(icon: MousseIcons.plus, size: 18, color: MousseColor.text)
                    Text("With an icon")
                }
            }
            .buttonStyle(MousseButtonStyle(full: true))
        }
        .plainRow()
    }

    @ViewBuilder private var icons: some View {
        HStack(spacing: 0) {
            IconButton(icon: MousseIcons.plus, label: "Add", color: MousseColor.accentText) {}
            IconButton(icon: MousseIcons.back, label: "Back", color: MousseColor.text) {}
            IconButton(icon: MousseIcons.search, label: "Search") {}
            IconButton(icon: MousseIcons.more, label: "More") {}
            IconButton(icon: MousseIcons.close, label: "Close, disabled") {}.disabled(true)
            CopyButton("Copy", text: "Copied from the component gallery")
        }
        .plainRow()
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 72), spacing: MousseTokens.space2)], spacing: MousseTokens.space2) {
            ForEach(MousseIcons.all, id: \.name) { icon in
                VStack(spacing: 2) {
                    IconTile(icon: icon, color: MousseColor.textSecondary)
                    caption(icon.name)
                }
            }
        }
        .plainRow()
    }

    private var fields: some View {
        VStack(alignment: .leading, spacing: MousseTokens.space3) {
            MousseField(label: "Empty") {
                TextField("", text: $empty, prompt: Text("A placeholder").foregroundColor(MousseColor.placeholder))
            }
            MousseField(label: "Filled") { TextField("", text: $filled) }
            MousseField(label: "Disabled") { TextField("", text: .constant("Can’t change this")) }.disabled(true)
            SearchField(label: "Search threads", text: $search)
            SearchField(label: "Search threads", text: $searching)
        }
        .plainRow()
    }

    @ViewBuilder private var statuses: some View {
        let tones: [(Tone, String)] = [
            (.neutral, "Neutral"), (.running, "Running"), (.success, "Success"), (.warning, "Warning"),
            (.danger, "Danger"), (.needsYou, "Needs you"), (.accent, "Accent"),
        ]
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 100), alignment: .leading)], alignment: .leading, spacing: MousseTokens.space2) {
            ForEach(tones.indices, id: \.self) { index in StatusChip(text: tones[index].1, tone: tones[index].0) }
        }
        .plainRow()
        let marks = [
            ThreadStatus(label: "Working", tone: .running, icon: nil), ThreadStatus(label: "Needs you", tone: .needsYou, icon: MousseIcons.question),
            ThreadStatus(label: "Waiting", tone: .neutral, icon: MousseIcons.info), ThreadStatus(label: "Paused", tone: .warning, icon: MousseIcons.info),
            ThreadStatus(label: "Done", tone: .success, icon: MousseIcons.check), ThreadStatus(label: "Failed", tone: .danger, icon: MousseIcons.alert),
        ]
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 100), alignment: .leading)], alignment: .leading, spacing: MousseTokens.space2) {
            ForEach(marks.indices, id: \.self) { index in
                HStack(spacing: 5) {
                    StatusMark(status: marks[index])
                    Text(marks[index].label).font(MousseType.footnote).foregroundStyle(marks[index].tone.color)
                }
            }
        }
        .plainRow()
    }

    private static func minutesAgo(_ minutes: Double) -> String {
        ISO8601DateFormatter().string(from: Date().addingTimeInterval(-minutes * 60))
    }

    /// Rows on the list's raised card, as the screens build them, then the same kind of rows in a GroupCard.
    @ViewBuilder private var lists: some View {
        Group {
            HStack(spacing: 12) {
                IconTile(icon: MousseIcons.computer)
                VStack(alignment: .leading, spacing: 4) {
                    Text("Studio Mac").font(MousseType.rowTitle).foregroundStyle(MousseColor.text)
                    StatusChip(text: "Connected", tone: .success)
                }
                Spacer(minLength: 8)
                Chevron()
            }
            .padding(.vertical, 6)
            HStack(spacing: 12) {
                IconTile(icon: MousseIcons.mouse)
                VStack(alignment: .leading, spacing: 3) {
                    Text("Bots").font(MousseType.rowTitle).foregroundStyle(MousseColor.text)
                    Text("Chat with this computer’s bots").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                }
                Spacer(minLength: 8)
                Chevron()
            }
            .padding(.vertical, 6)
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 5) {
                    StatusMark(status: ThreadStatus(label: "Working", tone: .running, icon: nil))
                    Text("Working · \(relativeAge(Self.minutesAgo(5)) ?? "")").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                }
                Text("A row without art, whose title is long enough to wrap onto a second line")
                    .font(MousseType.rowTitle).foregroundStyle(MousseColor.text).lineLimit(2)
            }
            .padding(.vertical, 5)
        }
        .listRowBackground(MousseColor.raised)
        .listRowSeparatorTint(MousseColor.line)
        GroupCard {
            HStack(spacing: 12) {
                IconTile(icon: MousseIcons.folder, color: MousseColor.textSecondary)
                Text("In a GroupCard").font(MousseType.rowTitle).foregroundStyle(MousseColor.text)
                Spacer(minLength: 8)
                Chevron()
            }
            .padding(MousseTokens.space4)
            Rectangle().fill(MousseColor.line).frame(height: 1).padding(.leading, MousseTokens.space4)
            HStack(spacing: 12) {
                IconTile(icon: MousseIcons.chat, color: MousseColor.success)
                Text("Aged \(relativeAge(Self.minutesAgo(60 * 26)) ?? "")").font(MousseType.rowTitle).foregroundStyle(MousseColor.text)
                Spacer(minLength: 8)
            }
            .padding(MousseTokens.space4)
        }
        .plainRow(top: MousseTokens.space2)
    }

    @ViewBuilder private var states: some View {
        StateView(icon: MousseIcons.computer, title: "No paired computers",
                  message: "Pair this phone with Mousse on your computer to open its threads here.", action: "Pair a computer")
            .plainRow()
        StateView(icon: MousseIcons.alert, title: "Couldn’t load threads.", tone: .danger, action: "Try again").plainRow()
        StateView(icon: MousseIcons.offline, title: "Offline", message: "The computer is asleep or off the network.", tone: .warning)
            .plainRow()
        StateView(icon: MousseIcons.mouse, title: "With art", message: "A StateView can show any art in place of its icon.") {
            FaceView(layers: Self.layers("mousse", "idle"), look: Self.mousse, size: MousseTokens.faceHero)
        }
        .plainRow()
        SkeletonRows(count: 2).plainRow()
        SkeletonRows(count: 2, leading: false).plainRow()
    }

    @ViewBuilder private var progress: some View {
        HStack(spacing: MousseTokens.space4) {
            Spinner()
            Spinner(size: 20, color: MousseColor.accent)
            WorkingDots()
            WorkingDots(color: MousseColor.textSecondary)
        }
        .plainRow()
        ShimmerText(text: "Working…").plainRow()
    }

    @ViewBuilder private var surfaces: some View {
        Text("Card (lit)").font(MousseType.body).foregroundStyle(MousseColor.text)
            .frame(maxWidth: .infinity, minHeight: 32, alignment: .leading).padding(MousseTokens.space4)
            .lit(RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous))
            .plainRow()
        Text("litCard()").font(MousseType.body).foregroundStyle(MousseColor.text)
            .frame(maxWidth: .infinity, alignment: .leading).litCard()
            .plainRow()
        Text("mousseCard()").font(MousseType.body).foregroundStyle(MousseColor.text)
            .frame(maxWidth: .infinity, alignment: .leading).mousseCard()
            .plainRow()
        Text("Composer").font(MousseType.body).foregroundStyle(MousseColor.placeholder)
            .frame(maxWidth: .infinity, minHeight: 24, alignment: .leading).padding(MousseTokens.space4)
            .lit(RoundedRectangle(cornerRadius: MousseTokens.radiusComposer, style: .continuous), kind: .composer)
            .plainRow()
        HStack(spacing: MousseTokens.space3) {
            Text("Pill").font(MousseType.subhead).foregroundStyle(MousseColor.text)
                .padding(.horizontal, 14).padding(.vertical, 8).lit(Capsule(), kind: .pill)
            Circle().fill(sendGradient).frame(width: MousseTokens.sendButton, height: MousseTokens.sendButton)
                .overlay(IconView(icon: MousseIcons.send, size: 18, color: MousseColor.onAccent))
            caption("sendGradient")
        }
        .plainRow()
        Text("Selected band").font(MousseType.body).foregroundStyle(MousseColor.text)
            .frame(maxWidth: .infinity, minHeight: 24, alignment: .leading)
            .padding(.horizontal, MousseTokens.space3).padding(.vertical, 12)
            .selectedBand(RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
            .plainRow()
    }

    private var sheet: some View {
        NavigationView {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 2) {
                    SectionLabel(text: "ChoiceRows and SheetNotes on the lit sheet")
                        .padding(.leading, MousseTokens.space4).padding(.top, MousseTokens.space2).padding(.bottom, 6)
                    ChoiceRow(title: "Fast", detail: "Quick answers", selected: choice == "Fast", icon: MousseIcons.sparkle) { choice = "Fast" }
                    ChoiceRow(title: "Thorough", detail: "Slower and more careful", selected: choice == "Thorough", icon: MousseIcons.code) {
                        choice = "Thorough"
                    }
                    ChoiceRow(title: "Unavailable", detail: "Disabled", icon: MousseIcons.lock) {}.disabled(true)
                    SheetNote(text: "A quiet note inside a sheet.")
                    SheetNote(text: "A refusal, in the danger tone.", tone: .danger)
                }
                .padding(.vertical, MousseTokens.space2)
            }
            .mousseSheetSurface()
            .navigationTitle("Pick a model")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .navigationBarTrailing) {
                    Button("Close") { sheetOpen = false }.font(MousseType.subhead).foregroundStyle(MousseColor.accentText)
                }
            }
        }
        .navigationViewStyle(.stack)
    }

    /// The happy pose is shown through `happy`, which swaps the idle layers for the happy ones.
    private static func layers(_ kind: String, _ state: String) -> [String] {
        let s = state == "happy" ? "idle" : state
        return kind == "mousse"
            ? ["mousse-\(s)-body-purple.webp", "mousse-\(s)-acc-headphones.webp", "mousse-\(s)-eyes-round-white.webp"]
            : ["mouse-\(s)-body-teal.webp", "mouse-\(s)-eyes-dot.webp", "mouse-\(s)-acc-glasses.webp"]
    }

    private var faces: some View {
        let rows: [(String, String, Bool)] = [
            ("Mousse, layers", "mousse", false), ("Mouse, layers", "mouse", false),
            ("Mousse, flat", "mousse", true), ("Mouse, flat", "mouse", true),
        ]
        return VStack(alignment: .leading, spacing: MousseTokens.space2) {
            ForEach(rows.indices, id: \.self) { row in
                let (title, kind, flat) = rows[row]
                caption(title)
                HStack(spacing: 0) {
                    ForEach(Self.faceStates.indices, id: \.self) { index in
                        let state = Self.faceStates[index]
                        VStack(spacing: 2) {
                            FaceView(layers: flat ? [] : Self.layers(kind, state),
                                     look: (kind == "mousse" ? Self.mousse : Self.mouse).with(state: state),
                                     seed: Int32(index), label: "\(title), \(state)", happy: state == "happy")
                            Text(state.replacingOccurrences(of: "_", with: " ")).font(MousseType.caption)
                                .foregroundStyle(MousseColor.textMuted).multilineTextAlignment(.center)
                        }
                        .frame(maxWidth: .infinity)
                    }
                }
            }
            HStack(spacing: MousseTokens.space4) {
                FaceView(layers: Self.layers("mousse", "idle"), look: Self.mousse, size: MousseTokens.faceHero, label: "Hero face")
                VStack(alignment: .leading, spacing: 4) {
                    caption("faceHero, live")
                    HStack(spacing: MousseTokens.space2) {
                        FaceView(layers: Self.layers("mouse", "working"), look: Self.mouse, size: MousseTokens.faceMessage, motion: .blink)
                        caption("Blink")
                        FaceView(layers: Self.layers("mouse", "working"), look: Self.mouse, size: MousseTokens.faceMessage, motion: .still)
                        caption("Still")
                    }
                }
            }
        }
        .plainRow()
    }

    private var typeScale: some View {
        let styles: [(String, Font)] = [
            ("largeTitle", MousseType.largeTitle), ("title", MousseType.title), ("headline", MousseType.headline),
            ("rowTitle", MousseType.rowTitle), ("body", MousseType.body), ("bodyStrong", MousseType.bodyStrong),
            ("callout", MousseType.callout), ("subhead", MousseType.subhead), ("footnote", MousseType.footnote),
            ("caption", MousseType.caption), ("code", MousseType.code), ("codeSmall", MousseType.codeSmall),
        ]
        return VStack(alignment: .leading, spacing: 4) {
            ForEach(styles.indices, id: \.self) { index in
                Text(styles[index].0).font(styles[index].1).foregroundStyle(MousseColor.text)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .plainRow()
    }
}
