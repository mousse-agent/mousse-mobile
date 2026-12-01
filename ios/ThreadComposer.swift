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

/// Desktop's composer on a phone, laid out as WhatsApp's (MessageComposer): one line, the emoji button at its start,
/// the paperclip and the microphone at its end, and the round send button beside it, turning into Stop while a turn runs
/// and into Done while dictating. `safeAreaInset` keeps it directly on the keyboard. Once the keyboard is up and the
/// first letter is typed, emoji and the microphone step aside for the text; they come back when the field is emptied.
/// The paperclip opens Photos, Camera and Files. `/` at the start of a message lists the computer's commands and skills,
/// `/` after a space or a line break its skills, and `@` its skills and files; in a bot chat `@` lists the other bots
/// to tag (`mentionBots`). The thread's model, effort and access live in its title bar's controls.
struct ThreadComposer: View {
    let composer: MobileComposer
    let working: Bool
    var controls: MobileThreadActions? = nil
    var runId: String? = nil
    var enabled = true
    var photoLimit = 16
    var onFocusChange: (Bool) -> Void = { _ in }
    var computer = ""
    /// Opens the new-thread sheet, for `/new`; the command is left out without it.
    var newThread: (() -> Void)? = nil
    var placeholder = "Message"
    /// A model or access change is on its way: sends wait for it.
    var settingsSaving = false
    /// A bot chat's other bots, for `@`.
    var mentionBots: BotMentionFeed? = nil
    /// Gets the draft's length as it changes (an empty thread's mark fills with it).
    var onDraft: ((Int) -> Void)? = nil
    /// The message being answered, shown over the field; `onReplyDone` drops it.
    var reply: ReplyDraft? = nil
    var onReplyDone: () -> Void = {}
    @FocusState private var messageFocused: Bool
    @State private var commands: ComposerCommands?
    @State private var listShowing = false
    @StateObject private var bots = BotMentions()
    @State private var botListShowing = false
    /// The keyboard is on screen (a hardware keyboard's bar counts).
    @State private var keyboardShown = false
    /// Where the composer's top is on screen, for the room the list has above it.
    @State private var composerTop: CGFloat = 0
    @Environment(\.verticalSizeClass) private var verticalSize
    /// Typing in landscape on an iPhone leaves no room above the composer (the navigation bar covers it), so the list
    /// takes the control row's place inside the composer instead.
    private var listInside: Bool { verticalSize == .compact }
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
    private var ready: Bool { enabled && !settingsSaving && !sending && !listening && (pending || !noWords || attached) }
    /// Typing with the keyboard up: emoji and the microphone step aside so the text has the room (not while the emoji
    /// panel is open, where the button is the way back to the keyboard).
    private var typing: Bool { messageFocused && keyboardShown && !text.isEmpty && !emojiOpen && !listening }

    /// Closes a `/` or `@` list until the next keystroke; says whether one was open.
    private func closeLists() -> Bool {
        let open = listShowing || botListShowing
        commands?.dismiss()
        bots.dismiss()
        return open
    }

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
        // The keyboard came back for the message field (a tap on it): the panel gives way. Leaving the field closes a
        // `/` or `@` list until the next keystroke.
        .onChange(of: messageFocused) { focused in
            if focused { emojiOpen = false } else { _ = closeLists() }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillChangeFrameNotification)) { note in
            guard let frame = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect else { return }
            let screen = UIScreen.main.bounds.height
            let home = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first?
                .safeAreaInsets.bottom ?? 0
            let height = screen - frame.minY - home
            if height > 100 { keyboardHeights[verticalSize == .compact] = height }
            keyboardShown = frame.minY < screen - 1 && frame.height > 0
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in
            keyboardShown = false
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
                Text(notice).font(MousseType.footnote).foregroundStyle(MousseColor.danger).padding(.leading, 10)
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
                .padding(.leading, 4)
            }
            MessageComposer(text: $text, focused: $messageFocused, enabled: !locked && !listening, placeholder: placeholder,
                            // Escape on a hardware keyboard closes a `/` or `@` list, as on desktop.
                            onEscape: closeLists) {
                if listInside { lists(room: nil).padding([.horizontal, .top], 4) }
                if let reply { ReplyPreviewBar(title: reply.title, snippet: reply.snippet, onClose: onReplyDone) }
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
                // Emoji at the start, as WhatsApp's; folded away it leaves the text its usual margin.
                Tucked(hidden: typing || listening, slide: 12, rest: MousseTokens.space4) {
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
                    .disabled(locked || typing || listening)
                    .opacity(locked ? 0.4 : 1)
                }
            } trailing: {
                if canSteer {
                    Button("Steer") { steer() }
                        .font(MousseType.subhead).foregroundStyle(settingsSaving || sending ? MousseColor.textMuted : MousseColor.accentText)
                        .padding(.horizontal, 12).padding(.vertical, 7)
                        .background(MousseColor.accentTint, in: Capsule())
                        .frame(minHeight: 44)
                        .padding(.trailing, 2)
                        .disabled(settingsSaving || sending)
                }
                if photoLimit > 0 && !listening {
                    IconButton(icon: MousseIcons.paperclip, label: "Attach") { attaching = true }
                        .disabled(locked)
                        .opacity(locked ? 0.4 : 1)
                }
                if listening {
                    // The dictated text keeps clear of the rounded end.
                    Color.clear.frame(width: MousseTokens.space3, height: 1)
                } else {
                    Tucked(hidden: typing) {
                        MicButton(listening: false, enabled: !locked && !typing) { startDictation() }
                    }
                }
            } action: {
                SendButton(kind: listening ? .done : pending ? .retry : stopping ? .stop : working ? .queue : .send,
                           ready: listening ? true : stopping ? !sending : ready,
                           busy: listening ? dictation.finishing : sending) {
                    if listening { dictation.finish() } else if stopping { stop() } else { send() }
                }
            } bottom: {
                // While dictating, desktop's recorder fills the field's bottom line: the time, the wave and Cancel; Done
                // is the round button.
                if listening {
                    DictationListeningBar(dictation: dictation).padding(.trailing, 2)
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
        .padding(.horizontal, MousseTokens.space2)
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
                    lists(room: roomAbove)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.horizontal, MousseTokens.space2)
                        .padding(.bottom, 2)
                }
            }
        }
        // Opaque down to the screen's edge, so the transcript never shows under the composer or the home indicator.
        .background(MousseColor.canvas.ignoresSafeArea(.container, edges: .bottom))
        .onChange(of: messageFocused, perform: onFocusChange)
        .onAppear {
            pending = composer.hasPending()
            onDraft?(text.count)
        }
        .task(id: controls.map(ObjectIdentifier.init)) {
            if let controls, commands?.controls !== controls {
                commands = ComposerCommands(controls: controls, computer: computer, canStartThread: newThread != nil)
            }
        }
        .onChange(of: text) { value in
            commands?.typed()
            bots.typed()
            onDraft?(value.count)
        }
        // Starting a reply puts the caret in the field, as a chat app does.
        .onChange(of: reply) { started in
            if started != nil && enabled { messageFocused = true }
        }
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
            // The camera or a picture covers the screen, which counts as leaving it; the picked things stay for when
            // it closes.
            let covered = shooting || PictureCover.open
            if !sending && !covered { dropAttachments() }
            // Leaving stops listening and keeps what was heard; a cover doesn't.
            if !covered { dictation.finish() }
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

    /// The room between the composer's top and the navigation bar.
    private var roomAbove: CGFloat? {
        guard composerTop > 0 else { return nil }
        let window = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
            .flatMap(\.windows).first { $0.isKeyWindow }
        let navigationBar: CGFloat = 44
        return composerTop - (window?.safeAreaInsets.top ?? 47) - navigationBar - 8
    }

    /// The lists above the field: the `/` and `@` list of a thread, or a bot chat's `@` list of bots to tag.
    private func lists(room: CGFloat?) -> some View {
        VStack(spacing: 0) {
            commandList(room: room)
            if let mentionBots, enabled, !pending {
                BotMentionList(mentions: bots, text: $text, feed: mentionBots, onShowing: { botListShowing = $0 },
                               room: room) { edited in
                    text = edited
                    messageFocused = true
                }
            }
        }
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
        let typed: String
        if pending || attached {
            typed = text
        } else if let instead = runCommand(text) {
            typed = instead
        } else {
            return
        }
        // A bot picked from the `@` list goes as desktop's tag.
        let message = mentionBots == nil ? typed : bots.expand(typed)
        // A picked skill is written `@name`; it goes with the message as its skill, as on desktop.
        let skill = pending ? nil : commands?.skill(in: message)
        // A reply goes as desktop sends it: a quote in the text, and in a bot chat the answered message's id.
        let quoting = pending ? nil : reply
        sending = true
        notice = nil
        sendTrace("tap")
        Task {
            let result: MobileSendResult
            if pending {
                result = await composer.retry()
            } else {
                let words = skill?.text ?? message
                result = await composer.sendMessage(text: quoting?.quote.map { quotedReply(quote: $0, message: words) } ?? words,
                                                    photos: photos, files: files.map(\.file), skill: skill?.skillId,
                                                    replyTo: quoting?.messageId)
            }
            sendTrace("finished")
            pending = composer.hasPending()
            sending = false
            // A message the computer may still take keeps its reply in the pending copy; the bar goes either way.
            if quoting != nil && (result.failure == nil || pending) { onReplyDone() }
            if let failure = result.failure {
                notice = result.reason ?? failure.label
            } else {
                text = ""
                bots.sent()
                dropAttachments()
            }
        }
    }

    private func steer(_ draft: String? = nil) {
        guard let controls, let runId else { return }
        sending = true
        notice = nil
        let draft = draft ?? text
        let quoting = reply
        Task {
            let failure = await controls.steer(run: runId, text: quoting?.quote.map { quotedReply(quote: $0, message: draft) } ?? draft)
            sending = false
            if let failure {
                notice = failure.reason
            } else {
                text = ""
                if quoting != nil { onReplyDone() }
            }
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

    /// Pictures the bubble can't show from this phone's copies, counted in words instead.
    private var photosLeft: UInt32 { row.photos > UInt32(row.pictures.count) ? row.photos - UInt32(row.pictures.count) : 0 }

    var body: some View {
        VStack(alignment: .trailing, spacing: 4) {
            if !row.text.isEmpty || photosLeft > 0 || row.files > 0 {
                VStack(alignment: .leading, spacing: 6) {
                    if !row.text.isEmpty {
                        ForEach(Array(sentParts(row.text).enumerated()), id: \.offset) { _, part in
                            if part.quote {
                                ReplyQuote(title: nil, snippet: part.text)
                            } else {
                                Text(plainBotTags(text: part.text)).font(MousseType.body).foregroundStyle(MousseColor.text)
                            }
                        }
                    }
                    if photosLeft > 0 {
                        HStack(spacing: 6) {
                            IconView(icon: MousseIcons.image, size: 16, color: MousseColor.textSecondary)
                            Text(photosLeft == 1 ? "Photo" : "\(photosLeft) photos").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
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
            }
            if !row.pictures.isEmpty {
                // Your pictures at once, from this phone's copies, until the computer's copy replaces the message.
                MessageMedia(items: row.pictures.map(localPicture), reader: .local, message: row.id)
                    .padding(.top, 2)
            }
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

/// The room above a message: small within a run of messages from one side, more where the side changes.
func messageGap(grouped: Bool) -> CGFloat { grouped ? 3 : 14 }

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
    /// A sharper decode of the same picture (read from the phone's copy), swapped in when there is one.
    var sharper: (() async -> UIImage?)? = nil
    let close: () -> Void
    @State private var shown: UIImage?

    var body: some View {
        ZStack(alignment: .topLeading) {
            Color.black.ignoresSafeArea()
            ZoomableImage(image: shown ?? picture).id(shown == nil ? 0 : 1).ignoresSafeArea().accessibilityLabel(name)
            HStack(spacing: 0) {
                IconButton(icon: MousseIcons.close, label: "Close", color: .white, action: close)
                Text(name).font(MousseType.subhead).foregroundStyle(.white.opacity(0.85)).lineLimit(1)
            }
            .padding(.horizontal, 4)
        }
        .task {
            guard let sharper, let better = await sharper(), better.size.width > picture.size.width else { return }
            shown = better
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
