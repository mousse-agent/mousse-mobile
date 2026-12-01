import SwiftUI
import PhotosUI
import ImageIO
import UniformTypeIdentifiers

/// `base` with `heard` added at its end, with a space between where words would otherwise touch. SwiftUI's field
/// doesn't say where its caret is, so dictation adds to the end.
func withHeard(_ base: String, _ heard: String) -> String {
    guard !heard.isEmpty else { return base }
    guard let last = base.last, !last.isWhitespace else { return base + heard }
    return base + " " + heard
}

/// Why dictation couldn't listen, with the way to Settings when a permission is off.
private struct DictationNote: View {
    let message: String
    let settings: Bool
    let openSettings: () -> Void
    let dismiss: () -> Void

    var body: some View {
        HStack(spacing: 4) {
            Text(message).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                .frame(maxWidth: .infinity, alignment: .leading).padding(.leading, 6)
            if settings {
                Button("Settings", action: openSettings)
                    .font(MousseType.footnote).foregroundStyle(MousseColor.accentText).frame(minHeight: 44)
            }
            IconButton(icon: MousseIcons.close, label: "Dismiss", size: 16, action: dismiss)
        }
    }
}

/// A file other than a picture waiting to go with a message: its copy on this phone and its size.
struct PickedFile {
    let file: MobileFile
    let size: UInt64
}

/// Desktop's composer on a phone (MessageComposer): the paperclip, the field and send in one raised, rounded field that
/// grows with the text, send turning into Stop while a turn runs. `safeAreaInset` keeps it directly on the keyboard. The
/// paperclip opens Photos, Camera and Files. Below the field sit `/` and the thread's model, effort and access when the
/// computer offers them.
struct ThreadComposer: View {
    let composer: MobileComposer
    let working: Bool
    var controls: MobileThreadActions? = nil
    var runId: String? = nil
    var enabled = true
    var photoLimit = 16
    var onFocusChange: (Bool) -> Void = { _ in }
    var settings: MobileConversation?
    var computer = ""
    /// Opens the new-thread sheet, for `/new`; the command is left out without it.
    var newThread: (() -> Void)? = nil
    @FocusState private var messageFocused: Bool
    @State private var commands: ComposerCommands?
    @State private var listShowing = false
    /// Where the composer's top is on screen, for the room the list has above it.
    @State private var composerTop: CGFloat = 0
    @Environment(\.verticalSizeClass) private var verticalSize
    /// Typing in landscape on an iPhone leaves no room above the composer (the navigation bar covers it), so the list
    /// takes the control row's place inside the composer instead.
    private var listInside: Bool { verticalSize == .compact }
    @State private var savingSettings = false
    @State private var text = ""
    @State private var photos: [MobilePhoto] = []
    @State private var files: [PickedFile] = []
    @State private var attaching = false
    /// The attach sheet's choice, run once the sheet has gone.
    @State private var afterAttach: AttachOption?
    @State private var policy: MobileFilePolicy?
    @State private var picking = false
    @State private var shooting = false
    @State private var importing = false
    @State private var sending = false
    @State private var pending = false
    @State private var notice: String?
    @State private var discarding = false
    @Environment(\.dictationSource) private var makeDictationSource
    /// Dictation (the phone's own recognizer): what is heard streams onto the end of the field, the final text replaces
    /// it, and Cancel puts the field back as it was.
    @StateObject private var dictation = Dictation()
    @State private var heardInto: String?
    /// The emoji panel takes the keyboard's place at the keyboard's height; its search field brings the keyboard back
    /// under a short panel. Picks go on the end of the message.
    @State private var emojiOpen = false
    @State private var emojiSearching = false
    @State private var recentPicks: [String] = []
    /// The keyboard's height above the home indicator, by whether the screen is short (landscape).
    @State private var keyboardHeights: [Bool: CGFloat] = [:]

    private var blank: Bool { text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
    private var attached: Bool { !photos.isEmpty || !files.isEmpty }
    private var locked: Bool { !enabled || pending || sending }
    private var listening: Bool { dictation.listening }
    private var stopping: Bool { working && controls != nil && runId != nil && !pending && blank && !attached && !listening }
    private var canSteer: Bool {
        working && controls != nil && runId != nil && !pending && !attached && !blank && !listening &&
            commands?.command(text) == nil
    }
    /// As on desktop, a picked skill needs words to go with it.
    private var noWords: Bool {
        (commands?.skill(in: text)?.text ?? text).trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }
    private var ready: Bool { enabled && !savingSettings && !sending && !listening && (pending || !noWords || attached) }

    var body: some View {
        VStack(spacing: 0) {
            composerBody
            if emojiOpen { emojiPanel }
        }
        .onChange(of: emojiOpen) { open in
            guard open else { return }
            emojiSearching = false
            // Recent is read when the panel opens, so it doesn't move under the finger while picking.
            recentPicks = EmojiRecents().load()
        }
        // The keyboard came back for the message field (a tap on it): the panel gives way.
        .onChange(of: messageFocused) { focused in if focused { emojiOpen = false } }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillChangeFrameNotification)) { note in
            guard let frame = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect else { return }
            let screen = UIScreen.main.bounds.height
            let home = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first?
                .safeAreaInsets.bottom ?? 0
            let height = screen - frame.minY - home
            if height > 100 { keyboardHeights[verticalSize == .compact] = height }
        }
    }

    /// The emoji panel under the composer, reaching the screen's edge as the keyboard did.
    private var emojiPanel: some View {
        let short = verticalSize == .compact
        let full = min(keyboardHeights[short] ?? (short ? 160 : 260), UIScreen.main.bounds.height * 0.5)
        return EmojiPicker(groups: [EmojiCatalog.recent(recentPicks)].compactMap { $0 } + EmojiCatalog.groups,
                           searching: emojiSearching,
                           height: emojiSearching ? EmojiPickerMetrics.searchingHeight : full,
                           onPick: { item in
                               guard !locked && !listening else { return }
                               text += item.emoji
                               EmojiRecents().add(item.emoji)
                           },
                           onBackspace: {
                               // A Character is a whole emoji, flag or family.
                               if !locked && !listening && !text.isEmpty { text.removeLast() }
                           },
                           onSearchFocus: { emojiSearching = $0 },
                           search: { EmojiCatalog.search($0) })
            .background(MousseColor.chrome.ignoresSafeArea(.container, edges: .bottom))
    }

    private var composerBody: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let notice {
                Text(notice).font(MousseType.footnote).foregroundStyle(MousseColor.danger).padding(.leading, 6)
            }
            if let message = dictation.message {
                DictationNote(message: message, settings: dictation.settingsNeeded,
                              openSettings: dictation.openSettings, dismiss: dictation.dismissMessage)
            }
            if enabled && pending && !sending {
                HStack(spacing: 6) {
                    IconView(icon: MousseIcons.alert, size: 16, color: MousseColor.warning)
                    Text("Not sent yet").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                    Spacer()
                    Button("Discard pending message") { discarding = true }
                        .font(MousseType.footnote).foregroundStyle(MousseColor.danger).frame(minHeight: 44)
                }
            }
            MessageComposer(text: $text, focused: $messageFocused, enabled: !locked && !listening) {
                if listInside { commandList(room: nil).padding([.horizontal, .top], 4) }
                if attached {
                    AttachmentRow {
                        ForEach(photos, id: \.path) { photo in
                            PhotoAttachment(photo: photo, removable: !locked) {
                                discard(photo)
                                photos.removeAll { $0.path == photo.path }
                            }
                        }
                        ForEach(files, id: \.file.path) { picked in
                            AttachmentChip(name: picked.file.name, removable: !locked, file: true, detail: fileSize(picked.size)) {
                                try? FileManager.default.removeItem(atPath: picked.file.path)
                                files.removeAll { $0.file.path == picked.file.path }
                            }
                        }
                    }
                }
            } leading: {
                if photoLimit > 0 {
                    IconButton(icon: MousseIcons.paperclip, label: "Attach") { attaching = true }
                        .disabled(locked)
                        .opacity(locked ? 0.4 : 1)
                } else {
                    Spacer().frame(width: 12)
                }
            } trailing: {
                if !listening {
                    IconButton(icon: emojiOpen ? MousseIcons.keyboard : MousseIcons.smile,
                               label: emojiOpen ? "Keyboard" : "Emoji") {
                        if emojiOpen {
                            emojiOpen = false
                            messageFocused = true
                        } else {
                            messageFocused = false
                            emojiOpen = true
                        }
                    }
                    .disabled(locked)
                    .opacity(locked ? 0.4 : 1)
                    MicButton(listening: false, enabled: !locked) { startDictation() }
                }
                if canSteer {
                    Button("Steer") { steer() }
                        .font(MousseType.subhead).foregroundStyle(savingSettings || sending ? MousseColor.textMuted : MousseColor.accentText)
                        .padding(.horizontal, 12).padding(.vertical, 7)
                        .background(MousseColor.accentTint, in: Capsule())
                        .frame(minHeight: 44)
                        .disabled(savingSettings || sending)
                }
            } action: {
                SendButton(kind: pending ? .retry : stopping ? .stop : working ? .queue : .send,
                           ready: stopping ? !sending : ready, busy: sending) {
                    if stopping { stop() } else { send() }
                }
            } bottom: {
                // While dictating, desktop's recorder takes the controls' place: the time, the wave, Cancel and Done.
                if listening {
                    DictationListeningBar(dictation: dictation).padding(.horizontal, 4).padding(.bottom, 4)
                } else if let controls, let settings, !(listInside && listShowing) {
                    HStack(alignment: .top, spacing: 0) {
                        if let commands {
                            ComposerCommandButton(commands: commands, enabled: enabled && !sending && !pending)
                        }
                        ComposerSettings(controls: controls, state: settings, computer: computer,
                                         enabled: enabled && !sending && !pending, saving: $savingSettings)
                    }
                    .padding(.horizontal, 4).padding(.bottom, 2)
                }
            }
            .sheet(isPresented: $attaching, onDismiss: {
                let next = afterAttach
                afterAttach = nil
                next?.pick()
            }) {
                AttachSheet(options: attachOptions) { option in
                    afterAttach = option
                    attaching = false
                }
            }
            .task(id: attaching) {
                if attaching { policy = await composer.filePolicy() }
            }
            .fileImporter(isPresented: $importing, allowedContentTypes: [.item], allowsMultipleSelection: true) { result in
                guard case .success(let urls) = result, let allowed = policy, allowed.accepted, enabled else { return }
                Task { await add(urls, allowed) }
            }
        }
        .padding(.horizontal, MousseTokens.space3)
        .padding(.top, 6)
        .padding(.bottom, MousseTokens.space2)
        // The list hangs above the composer from a line along its top, over the transcript, so the field and keyboard
        // stay put.
        .overlay(alignment: .top) {
            Color.clear.frame(height: 0)
                .background(GeometryReader { proxy in
                    Color.clear.preference(key: ComposerTopKey.self, value: proxy.frame(in: .global).minY)
                })
                .overlay(alignment: .bottom) {
                if !listInside {
                    commandList(room: roomAbove)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.horizontal, MousseTokens.space3)
                        .padding(.bottom, 2)
                }
            }
        }
        // Opaque down to the screen's edge, so the transcript never shows under the composer or the home indicator.
        .background(MousseColor.canvas.ignoresSafeArea(.container, edges: .bottom))
        .onChange(of: messageFocused, perform: onFocusChange)
        .onAppear { pending = composer.hasPending() }
        .task(id: controls.map(ObjectIdentifier.init)) {
            if let controls, settings != nil, commands?.controls !== controls {
                commands = ComposerCommands(controls: controls, computer: computer, canStartThread: newThread != nil)
            }
        }
        .onChange(of: text) { _ in commands?.typed() }
        .onChange(of: dictation.listening) { now in
            if now { emojiOpen = false }
            if now { heardInto = text } else if let base = heardInto { text = base; heardInto = nil }
        }
        .onChange(of: dictation.partial) { heard in
            if dictation.listening, let base = heardInto { text = withHeard(base, heard) }
        }
        .onPreferenceChange(ComposerTopKey.self) { composerTop = $0 }
        .confirmationDialog("Discard pending message?", isPresented: $discarding) {
            Button("Discard", role: .destructive) {
                if composer.discardPending() {
                    pending = false
                    notice = nil
                    text = ""
                    dropAttachments()
                }
            }
        } message: {
            Text("The computer may already have received this message.")
        }
        .sheet(isPresented: $picking) {
            ThreadPhotoPicker(limit: max(1, photosLeft)) { picked, error in
                let room = enabled ? max(0, photosLeft) : 0
                photos.append(contentsOf: picked.prefix(room))
                picked.dropFirst(room).forEach(discard)
                notice = error
            }
        }
        .fullScreenCover(isPresented: $shooting) {
            CameraPicker { photo, problem in
                shooting = false
                if let photo {
                    if enabled && photosLeft > 0 { photos.append(photo) } else { discard(photo) }
                }
                if let problem { notice = problem }
            }
            .ignoresSafeArea()
        }
        .onDisappear {
            // The camera covers the screen, which counts as leaving it; the picked things stay for when it closes.
            if !sending && !shooting { dropAttachments() }
            // Leaving stops listening and keeps what was heard; a full-screen cover (a picture) counts as leaving.
            // The camera's cover doesn't.
            if !shooting { dictation.finish() }
        }
    }

    /// Room for more pictures. A bot's chat counts its files against the same limit.
    private var photosLeft: Int {
        photoLimit - photos.count - (policy?.pictures == true ? files.count : 0)
    }

    /// The paperclip's choices: Photos and Camera while the message has room for pictures, Files when this chat takes them.
    private var attachOptions: [AttachOption] {
        let left = photosLeft
        let camera = UIImagePickerController.isSourceTypeAvailable(.camera)
        return [
            AttachOption(icon: MousseIcons.image, title: "Photos",
                         detail: left > 0 ? nil : "This message has all the photos it can carry.", enabled: left > 0) {
                picking = true
            },
            AttachOption(icon: MousseIcons.camera, title: "Camera", detail: camera ? nil : "This phone has no camera.",
                         enabled: camera && left > 0) {
                shooting = true
            },
            AttachOption(icon: MousseIcons.file, title: "Files", detail: filesDetail(policy), enabled: policy?.accepted == true) {
                importing = true
            },
        ]
    }

    /// Copies picked files into the app's temporary folder for the message, refusing each first by what this chat takes
    /// (count, type, size).
    private func add(_ urls: [URL], _ allowed: MobileFilePolicy) async {
        var picked = files
        var refusal: String?
        let alongside = allowed.pictures ? photos.count : 0
        for url in urls {
            let count = UInt32(picked.count + alongside)
            let bytes = picked.reduce(UInt64(0)) { $0 + $1.size }
            let outcome = await Task.detached { () -> (PickedFile?, String?) in
                let scoped = url.startAccessingSecurityScopedResource()
                defer { if scoped { url.stopAccessingSecurityScopedResource() } }
                let name = url.lastPathComponent
                // A size the picker doesn't know is checked after the copy instead.
                let size = (try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize).flatMap { $0 > 0 ? UInt64($0) : nil }
                if let size, let reason = fileRefusal(policy: allowed, name: name, size: size, count: count, bytes: bytes) {
                    return (nil, reason)
                }
                let folder = FileManager.default.temporaryDirectory.appendingPathComponent("picked-files", isDirectory: true)
                let copy = folder.appendingPathComponent(UUID().uuidString)
                do {
                    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                    try FileManager.default.copyItem(at: url, to: copy)
                } catch {
                    return (nil, "That file couldn’t be opened.")
                }
                let copied = UInt64((try? copy.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0)
                if let reason = fileRefusal(policy: allowed, name: name, size: copied, count: count, bytes: bytes) {
                    try? FileManager.default.removeItem(at: copy)
                    return (nil, reason)
                }
                return (PickedFile(file: MobileFile(path: copy.path, name: name), size: copied), nil)
            }.value
            if let file = outcome.0 { picked.append(file) }
            if refusal == nil { refusal = outcome.1 }
        }
        files = picked
        notice = refusal
    }

    private func startDictation() {
        if dictation.source == nil { dictation.source = makeDictationSource() }
        // Bindings, not self: the dictation holds this closure, and holding the composer too would keep both alive.
        let field = $text, base = $heardInto
        dictation.onText = { heard in
            if let typed = base.wrappedValue { field.wrappedValue = withHeard(typed, heard) }
            base.wrappedValue = nil
        }
        dictation.start()
    }

    private func dropAttachments() {
        photos.forEach(discard)
        photos = []
        files.forEach { try? FileManager.default.removeItem(atPath: $0.file.path) }
        files = []
    }

    @ViewBuilder private var field: some View {
        Group {
            if #available(iOS 16, *) {
                TextField("Message", text: $text, axis: .vertical).lineLimit(1...6)
            } else {
                TextField("Message", text: $text)
            }
        }
        .focused($messageFocused)
        .font(MousseType.body)
        .foregroundStyle(MousseColor.text)
        .tint(MousseColor.accent)
        .padding(.vertical, 12)
        .frame(minHeight: 44)
        .disabled(locked)
        .accessibilityLabel("Message")
    }

    /// The room between the composer's top and the navigation bar.
    private var roomAbove: CGFloat? {
        guard composerTop > 0 else { return nil }
        let window = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
            .flatMap(\.windows).first { $0.isKeyWindow }
        let navigationBar: CGFloat = 44
        return composerTop - (window?.safeAreaInsets.top ?? 47) - navigationBar - 8
    }

    /// The `/` and `@` list, or the hint for a picked command, when the thread's computer offers them.
    @ViewBuilder private func commandList(room: CGFloat?) -> some View {
        if let commands, enabled, !pending {
            ComposerCommandList(commands: commands, text: $text, onShowing: { listShowing = $0 }, room: room) { action in
                switch action {
                case .edit(let value):
                    text = value
                    messageFocused = true
                case .run(let name):
                    _ = runCommand(text, picked: name)
                }
            }
        }
    }

    /// Runs a `/command` the thread's computer offers, as desktop's window does, instead of sending it: typed in full
    /// (`message`) or picked from the list (`picked`). Returns what to send instead: nil when the command was handled, the
    /// text after `/steer` when no turn runs, and `message` itself for anything that is not a command.
    private func runCommand(_ message: String, picked: String? = nil) -> String? {
        let found = picked == nil ? commands?.command(message) : nil
        guard let name = picked ?? found?.item.name else { return message }
        let rest = found?.argument ?? ""
        let running = working && runId != nil && controls != nil
        switch name {
        case "stop":
            if running { stop() } else { notice = "Nothing is running." }
        case "new":
            newThread?()
        case "skills":
            return nil
        case "steer":
            if rest.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                notice = "Type what to tell the agent after /steer."
            } else if running {
                steer(rest)
            } else {
                // With no turn running, desktop sends the text as an ordinary message.
                return rest
            }
            return nil
        default:
            return message
        }
        // A typed command is used up; a draft the list was opened over stays.
        if picked == nil || slashQuery(text: message) != nil { text = "" }
        return nil
    }

    private func send() {
        let message: String
        if pending || attached {
            message = text
        } else if let instead = runCommand(text) {
            message = instead
        } else {
            return
        }
        // A picked skill is written `@name`; it goes with the message as its skill, as on desktop.
        let skill = pending ? nil : commands?.skill(in: message)
        sending = true
        notice = nil
        sendTrace("tap")
        Task {
            let reply: MobileSendResult
            if pending {
                reply = await composer.retry()
            } else {
                reply = await composer.sendMessage(text: skill?.text ?? message, photos: photos, files: files.map(\.file),
                                                   skill: skill?.skillId)
            }
            sendTrace("finished")
            pending = composer.hasPending()
            sending = false
            if let failure = reply.failure {
                notice = reply.reason ?? failure.label
            } else {
                text = ""
                dropAttachments()
            }
        }
    }

    private func steer(_ draft: String? = nil) {
        guard let controls, let runId else { return }
        sending = true
        notice = nil
        let draft = draft ?? text
        Task {
            let failure = await controls.steer(run: runId, text: draft)
            sending = false
            if let failure { notice = failure.reason } else { text = "" }
        }
    }

    private func stop() {
        guard let controls, let runId else { return }
        sending = true
        Task {
            notice = await controls.stopTurn(run: runId)?.reason
            sending = false
        }
    }

    private func discard(_ photo: MobilePhoto) {
        try? FileManager.default.removeItem(atPath: photo.path)
    }
}

/// What the Files row says: what this chat takes, or why it takes nothing.
private func filesDetail(_ policy: MobileFilePolicy?) -> String? {
    guard let policy else { return "Checking what this computer takes…" }
    guard policy.accepted else { return policy.note }
    if policy.extensions.isEmpty { return "Any file, up to \(fileSize(policy.maxBytes)) together" }
    return "Documents, text, code and archives, up to \(fileSize(policy.maxBytes)) together"
}

func fileSize(_ bytes: UInt64) -> String {
    if bytes >= 1024 * 1024 {
        let megabytes = Double(bytes) / (1024 * 1024)
        return megabytes.rounded() == megabytes ? "\(Int(megabytes)) MB" : String(format: "%.1f MB", megabytes)
    }
    if bytes >= 1024 { return "\(bytes / 1024) KB" }
    return "\(bytes) bytes"
}

/// A picture waiting to go: its preview, made small off the main thread.
private struct PhotoAttachment: View {
    let photo: MobilePhoto
    let removable: Bool
    let remove: () -> Void
    @State private var preview: UIImage?

    var body: some View {
        AttachmentChip(name: photo.name, removable: removable, picture: preview, remove: remove)
            .task(id: photo.path) {
                preview = await Task.detached {
                    let url = URL(fileURLWithPath: photo.path)
                    guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
                          let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
                            kCGImageSourceCreateThumbnailFromImageAlways: true,
                            kCGImageSourceCreateThumbnailWithTransform: true,
                            kCGImageSourceThumbnailMaxPixelSize: 192,
                          ] as CFDictionary) else { return nil }
                    return UIImage(cgImage: image)
                }.value
            }
    }
}

/// The phone's camera, for one photo to go with the message. Asks for the camera itself the first time.
private struct CameraPicker: UIViewControllerRepresentable {
    let complete: (MobilePhoto?, String?) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(complete: complete) }

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let picker = UIImagePickerController()
        picker.sourceType = .camera
        picker.delegate = context.coordinator
        return picker
    }

    func updateUIViewController(_ picker: UIImagePickerController, context: Context) {}

    final class Coordinator: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        let complete: (MobilePhoto?, String?) -> Void

        init(complete: @escaping (MobilePhoto?, String?) -> Void) {
            self.complete = complete
        }

        func imagePickerController(_ picker: UIImagePickerController,
                                   didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
            guard let image = info[.originalImage] as? UIImage, let data = image.jpegData(compressionQuality: 0.85),
                  data.count <= 8 * 1024 * 1024 else {
                complete(nil, "That photo is too large to send.")
                return
            }
            let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".jpg")
            do {
                try data.write(to: file)
                complete(MobilePhoto(path: file.path, name: "Photo"), nil)
            } catch {
                complete(nil, "The photo couldn’t be saved on this phone.")
            }
        }

        func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
            complete(nil, nil)
        }
    }
}

func sendTrace(_ stage: String) {
    if ProcessInfo.processInfo.environment["MOUSSE_MOBILE_SEND_TRACE"] != nil {
        print("mobile send UI \(stage) \(ProcessInfo.processInfo.systemUptime * 1000) ms")
    }
}

/// A message on its way: your bubble at once, with Sending…, Sent or Failed to send under it.
struct OutgoingMessage: View {
    let row: MobileOutgoing
    var ownerTint = false

    var body: some View {
        VStack(alignment: .trailing, spacing: 4) {
            VStack(alignment: .leading, spacing: 6) {
                if !row.text.isEmpty { Text(row.text).font(MousseType.body).foregroundStyle(MousseColor.text) }
                if row.photos > 0 {
                    HStack(spacing: 6) {
                        IconView(icon: MousseIcons.image, size: 16, color: MousseColor.textSecondary)
                        Text(row.photos == 1 ? "Photo" : "\(row.photos) photos").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                    }
                }
                if row.files > 0 {
                    HStack(spacing: 6) {
                        IconView(icon: MousseIcons.paperclip, size: 16, color: MousseColor.textSecondary)
                        Text(row.files == 1 ? "File" : "\(row.files) files").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                    }
                }
            }
            .padding(.horizontal, 14).padding(.vertical, 10)
            .background(ownerTint ? MousseColor.ownerBubble : MousseColor.bubble, in: BubbleShape(owner: ownerTint))
            HStack(spacing: 4) {
                switch row.status {
                case .sending:
                    Spinner(size: 10, color: MousseColor.textMuted)
                    Text("Sending…").foregroundStyle(MousseColor.textMuted)
                case .sent:
                    IconView(icon: MousseIcons.check, size: 12, color: MousseColor.textMuted, weight: 2.4)
                    Text("Sent").foregroundStyle(MousseColor.textMuted)
                case .failed:
                    IconView(icon: MousseIcons.alert, size: 12, color: MousseColor.danger, weight: 2.2)
                    Text("Failed to send").foregroundStyle(MousseColor.danger)
                }
            }
            .font(MousseType.caption)
            .padding(.trailing, 4)
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
        .padding(.leading, 48)
        .onAppear { sendTrace("outbox row appeared") }
    }
}

/// A message bubble; your messages in a bot chat keep the phone client's tucked corner.
struct BubbleShape: Shape {
    var owner = false
    func path(in rect: CGRect) -> Path {
        if !owner { return Path(roundedRect: rect, cornerRadius: MousseTokens.radiusBubble, style: .continuous) }
        if #available(iOS 17, *) {
            return UnevenRoundedRectangle(topLeadingRadius: 18, bottomLeadingRadius: 18, bottomTrailingRadius: 5, topTrailingRadius: 18, style: .continuous).path(in: rect)
        }
        return Path(roundedRect: rect, cornerRadius: 18, style: .continuous)
    }
}

func watchOutbox(_ composer: MobileComposer, update: (MobileOutbox) -> Void) async {
    var next = composer.currentOutbox()
    while !Task.isCancelled {
        update(next)
        next = await composer.nextOutbox(after: next.revision)
    }
}

private struct ThreadPhotoPicker: UIViewControllerRepresentable {
    let limit: Int
    let complete: ([MobilePhoto], String?) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(complete: complete) }

    func makeUIViewController(context: Context) -> PHPickerViewController {
        var configuration = PHPickerConfiguration()
        configuration.filter = .images
        configuration.selectionLimit = limit
        configuration.preferredAssetRepresentationMode = .compatible
        let picker = PHPickerViewController(configuration: configuration)
        picker.delegate = context.coordinator
        return picker
    }

    func updateUIViewController(_ picker: PHPickerViewController, context: Context) {}

    final class Coordinator: NSObject, PHPickerViewControllerDelegate {
        let complete: ([MobilePhoto], String?) -> Void

        init(complete: @escaping ([MobilePhoto], String?) -> Void) {
            self.complete = complete
        }

        func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
            picker.dismiss(animated: true)
            Task { @MainActor in
                var photos: [MobilePhoto] = []
                var reason: String?
                for result in results {
                    if let photo = await copy(result.itemProvider) {
                        photos.append(photo)
                    } else {
                        reason = "That photo couldn’t be opened or is too large to send."
                    }
                }
                complete(photos, reason)
            }
        }

        private func copy(_ provider: NSItemProvider) async -> MobilePhoto? {
            let name = provider.suggestedName
            return await withCheckedContinuation { continuation in
                provider.loadFileRepresentation(forTypeIdentifier: "public.image") { url, _ in
                    guard let url,
                          let size = try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize,
                          size <= 8 * 1024 * 1024 else {
                        continuation.resume(returning: nil)
                        return
                    }
                    let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
                    do {
                        try FileManager.default.copyItem(at: url, to: file)
                        continuation.resume(returning: MobilePhoto(path: file.path, name: name ?? url.lastPathComponent))
                    } catch {
                        continuation.resume(returning: nil)
                    }
                }
            }
        }
    }
}

let threadPictures: NSCache<NSString, UIImage> = {
    let cache = NSCache<NSString, UIImage>()
    cache.countLimit = 16
    cache.totalCostLimit = 24 * 1024 * 1024
    return cache
}()

/// A picture in the transcript: a rounded thumbnail that opens full screen.
struct ThreadPicture: View {
    let media: MobileThreadMedia
    let owner: String
    let thread: String
    let message: String
    let item: MobileMedia
    /// Called once the picture is drawn at its real size, so the transcript can keep its end in view.
    var shown: () -> Void = {}
    @State private var picture: UIImage?
    @State private var reason: String?
    @State private var retry = 0
    @State private var viewing = false

    private var key: String {
        [owner, thread, message, item.index.map(String.init) ?? "", item.source ?? ""]
            .map { "\($0.utf8.count):\($0)" }.joined()
    }

    var body: some View {
        Group {
            if item.index == nil && item.source == nil {
                HStack(spacing: 8) {
                    IconView(icon: MousseIcons.file, size: 18)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(item.name).font(MousseType.subhead).foregroundStyle(MousseColor.text)
                        Text("Open this on the computer.").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                    }
                }
                .padding(12)
                .background(MousseColor.sunken, in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
            } else if let picture {
                let ratio = min(2.4, max(0.5, picture.size.width / max(1, picture.size.height)))
                Button { viewing = true } label: {
                    Image(uiImage: picture).resizable().scaledToFill()
                        .frame(width: ratio >= 1 ? 260 : 260 * ratio, height: ratio >= 1 ? 260 / ratio : 260)
                        .clipShape(RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous))
                        .overlay(RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous).stroke(MousseColor.line, lineWidth: 1))
                }
                .buttonStyle(.plain)
                .accessibilityLabel(item.name.isEmpty ? "Picture" : item.name)
                .accessibilityHint("Opens the picture")
                .fullScreenCover(isPresented: $viewing) {
                    PictureViewer(picture: picture, name: item.name.isEmpty ? "Picture" : item.name) { viewing = false }
                }
            } else if let reason {
                Button { retry += 1 } label: {
                    HStack(spacing: 8) {
                        IconView(icon: MousseIcons.refresh, size: 16)
                        Text("Picture can’t load · \(reason)").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                    }
                    .padding(12)
                    .background(MousseColor.sunken, in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
                }
                .buttonStyle(.plain)
            } else {
                RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous).fill(MousseColor.skeleton)
                    .frame(width: 180, height: 120)
                    .accessibilityLabel("Loading picture…")
            }
        }
        .task(id: "\(key)/\(retry)") {
            guard item.index != nil || item.source != nil else { return }
            if let cached = threadPictures.object(forKey: key as NSString) {
                picture = cached
                shown()
                return
            }
            reason = nil
            let reply = await media.image(message: message, item: item)
            guard !Task.isCancelled else { return }
            if let problem = reply.reason { reason = problem; return }
            guard let image = cachePicture(reply.bytes, key: key) else {
                reason = "Can’t be read"
                return
            }
            picture = image
            shown()
        }
        .onDisappear { if !viewing { picture = nil } }
    }
}

func cachePicture(_ bytes: Data, key: String) -> UIImage? {
    guard let source = CGImageSourceCreateWithData(bytes as CFData, nil),
          let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: 1024
          ] as CFDictionary) else { return nil }
    let shown = UIImage(cgImage: image)
    threadPictures.setObject(shown, forKey: key as NSString, cost: image.bytesPerRow * image.height)
    return shown
}

/// A picture on its own, on black: native pinch and double-tap zoom.
struct PictureViewer: View {
    let picture: UIImage
    let name: String
    let close: () -> Void

    var body: some View {
        ZStack(alignment: .topLeading) {
            Color.black.ignoresSafeArea()
            ZoomableImage(image: picture).ignoresSafeArea().accessibilityLabel(name)
            HStack(spacing: 0) {
                IconButton(icon: MousseIcons.close, label: "Close", color: .white, action: close)
                Text(name).font(MousseType.subhead).foregroundStyle(.white.opacity(0.85)).lineLimit(1)
            }
            .padding(.horizontal, 4)
        }
    }
}

struct ZoomableImage: UIViewRepresentable {
    let image: UIImage

    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeUIView(context: Context) -> UIScrollView {
        let scroll = UIScrollView()
        scroll.delegate = context.coordinator
        scroll.maximumZoomScale = 6
        scroll.minimumZoomScale = 1
        scroll.showsVerticalScrollIndicator = false
        scroll.showsHorizontalScrollIndicator = false
        scroll.backgroundColor = .black
        let view = UIImageView(image: image)
        view.contentMode = .scaleAspectFit
        view.translatesAutoresizingMaskIntoConstraints = false
        scroll.addSubview(view)
        NSLayoutConstraint.activate([
            view.widthAnchor.constraint(equalTo: scroll.frameLayoutGuide.widthAnchor),
            view.heightAnchor.constraint(equalTo: scroll.frameLayoutGuide.heightAnchor),
            view.leadingAnchor.constraint(equalTo: scroll.contentLayoutGuide.leadingAnchor),
            view.trailingAnchor.constraint(equalTo: scroll.contentLayoutGuide.trailingAnchor),
            view.topAnchor.constraint(equalTo: scroll.contentLayoutGuide.topAnchor),
            view.bottomAnchor.constraint(equalTo: scroll.contentLayoutGuide.bottomAnchor),
        ])
        context.coordinator.view = view
        let tap = UITapGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.toggle(_:)))
        tap.numberOfTapsRequired = 2
        scroll.addGestureRecognizer(tap)
        return scroll
    }

    func updateUIView(_ view: UIScrollView, context: Context) {}

    final class Coordinator: NSObject, UIScrollViewDelegate {
        weak var view: UIImageView?
        func viewForZooming(in scrollView: UIScrollView) -> UIView? { view }
        @objc func toggle(_ gesture: UITapGestureRecognizer) {
            guard let scroll = gesture.view as? UIScrollView else { return }
            scroll.setZoomScale(scroll.zoomScale > 1 ? 1 : 2.5, animated: true)
        }
    }
}

private struct ComposerTopKey: PreferenceKey {
    static let defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = nextValue() }
}
