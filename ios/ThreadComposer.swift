import SwiftUI
import PhotosUI
import ImageIO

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
    @FocusState private var messageFocused: Bool
    @State private var savingSettings = false
    @State private var text = ""
    @State private var photos: [MobilePhoto] = []
    @State private var picking = false
    @State private var sending = false
    @State private var pending = false
    @State private var notice: String?
    @State private var discarding = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let controls, let settings {
                ComposerSettings(controls: controls, state: settings, computer: computer, enabled: enabled && !sending && !pending, saving: $savingSettings)
            }
            if let notice { Text(notice).font(.caption) }
            ForEach(photos, id: \.path) { photo in
                Button {
                    discard(photo)
                    photos.removeAll { $0.path == photo.path }
                } label: {
                    Label(photo.name, systemImage: "xmark.circle")
                }
                .disabled(sending || pending)
            }
            if pending && !sending {
                Button("Discard pending message") { discarding = true }.font(.caption)
            }
            HStack {
                if photoLimit > 0 {
                    Button { picking = true } label: { Image(systemName: "photo.on.rectangle") }
                        .accessibilityLabel("Attach photos")
                        .disabled(sending || pending || photos.count >= photoLimit)
                }
                TextField("Message", text: $text)
                    .focused($messageFocused)
                    .textFieldStyle(.plain)
                    .padding(MousseTokens.gap)
                    .background(MousseTokens.bubble, in: RoundedRectangle(cornerRadius: MousseTokens.cardRadius))
                    .disabled(sending || pending)
                Button(sending ? "Sending…" : pending ? "Retry" : working ? "Queue message" : "Send") {
                    sending = true
                    notice = nil
                    sendTrace("tap")
                    Task {
                        let reply = pending ? await composer.retry() : await composer.send(text: text, photos: photos)
                        sendTrace("finished")
                        pending = composer.hasPending()
                        sending = false
                        if let failure = reply.failure {
                            notice = reply.reason ?? failure.label
                        } else {
                            notice = "Sent"
                            text = ""
                            photos.forEach(discard)
                            photos = []
                        }
                    }
                }
                .buttonStyle(.borderedProminent)
                .disabled(savingSettings || sending || (!pending && text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && photos.isEmpty))
            }
            if working, let controls, let runId, !pending, photos.isEmpty {
                Button("Steer") {
                    sending = true
                    notice = nil
                    let draft = text
                    Task {
                        let failure = await controls.steer(run: runId, text: draft)
                        sending = false
                        if let failure {
                            notice = failure.reason
                        } else {
                            text = ""
                        }
                    }
                }
                .disabled(savingSettings || sending || text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .onChange(of: messageFocused, perform: onFocusChange)
        .disabled(!enabled)
        .padding(MousseTokens.gap)
        .background(MousseTokens.raised, in: RoundedRectangle(cornerRadius: MousseTokens.bubbleRadius))
        .padding(.horizontal, MousseTokens.gap)
        .background(MousseTokens.canvas)
        .onAppear { pending = composer.hasPending() }
        .confirmationDialog("Discard pending message?", isPresented: $discarding) {
            Button("Discard", role: .destructive) {
                if composer.discardPending() {
                    pending = false
                    notice = nil
                    text = ""
                    photos.forEach(discard)
                    photos = []
                }
            }
        } message: {
            Text("The computer may already have received this message.")
        }
        .sheet(isPresented: $picking) {
            ThreadPhotoPicker(limit: max(1, photoLimit - photos.count)) { picked, error in
                if enabled && photoLimit > 0 { photos.append(contentsOf: picked) }
                else { picked.forEach(discard) }
                notice = error
            }
        }
        .onDisappear {
            if !sending { photos.forEach(discard); photos = [] }
        }
    }

    private func discard(_ photo: MobilePhoto) {
        try? FileManager.default.removeItem(atPath: photo.path)
    }
}

func sendTrace(_ stage: String) {
    if ProcessInfo.processInfo.environment["MOUSSE_MOBILE_SEND_TRACE"] != nil {
        print("mobile send UI \(stage) \(ProcessInfo.processInfo.systemUptime * 1000) ms")
    }
}

struct OutgoingMessage: View {
    let row: MobileOutgoing

    private var label: String {
        switch row.status {
        case .sending: return "You · Sending…"
        case .sent: return "You · Sent"
        case .failed: return "You · Failed to send"
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label).font(.caption).foregroundStyle(.secondary)
            if !row.text.isEmpty { Text(row.text) }
            if row.photos == 1 { Text("Photo") }
            if row.photos > 1 { Text("\(row.photos) photos") }
        }
        .padding(MousseTokens.gap)
        .background(MousseTokens.bubble, in: RoundedRectangle(cornerRadius: MousseTokens.bubbleRadius))
        .listRowBackground(MousseTokens.canvas)
        .listRowSeparator(.hidden)
        .onAppear { sendTrace("outbox row appeared") }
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

struct ThreadPicture: View {
    let media: MobileThreadMedia
    let owner: String
    let thread: String
    let message: String
    let item: MobileMedia
    @State private var picture: UIImage?
    @State private var reason: String?
    @State private var retry = 0

    private var key: String {
        [owner, thread, message, item.index.map(String.init) ?? "", item.source ?? ""]
            .map { "\($0.utf8.count):\($0)" }.joined()
    }

    var body: some View {
        Group {
            if item.index == nil && item.source == nil {
                Label(item.name, systemImage: "paperclip").font(.caption)
                Text("Open this on the computer.").font(.caption).foregroundStyle(.secondary)
            } else if let picture {
                Image(uiImage: picture).resizable().scaledToFit()
                    .frame(maxHeight: 360).accessibilityLabel(item.name.isEmpty ? "Picture" : item.name)
            } else if let reason {
                Button { retry += 1 } label: {
                    Label("Picture can’t load · \(reason)", systemImage: "photo")
                }
            } else {
                ProgressView("Loading picture…")
            }
        }
        .task(id: "\(key)/\(retry)") {
            guard item.index != nil || item.source != nil else { return }
            if let cached = threadPictures.object(forKey: key as NSString) {
                picture = cached
                return
            }
            reason = nil
            let reply = await media.image(message: message, item: item)
            guard !Task.isCancelled else { return }
            if let problem = reply.reason { reason = problem; return }
            guard let shown = cachePicture(reply.bytes, key: key) else {
                reason = "Can’t be read"
                return
            }
            picture = shown
        }
        .onDisappear { picture = nil }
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
