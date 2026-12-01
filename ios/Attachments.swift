import SwiftUI
import ImageIO

/// Where a message's pictures and files are read from: a thread or a bot chat on one computer. The core reads them over
/// the paired connection and keeps copies on disk (bounded); this side keeps a few decoded pictures in memory.
struct MediaReader {
    /// Names the chat in the picture cache: what it is, the computer, and the thread or bot.
    let scope: [String]
    let image: (_ message: String, _ item: MobileMedia) async -> MobileImage
    /// A file's size and type, when the computer can send the file.
    var info: ((MobileMedia) async -> MobileFileInfo)? = nil
    /// Reads a file into a file of the app's own, when the computer can send it.
    var save: ((MobileMedia, String) async -> MobileFileInfo)? = nil

    static func thread(_ media: MobileThreadMedia, computer: String, thread: String) -> MediaReader {
        MediaReader(scope: ["thread", computer, thread]) { message, item in await media.image(message: message, item: item) }
    }

    static func bot(_ media: MobileBotMedia, computer: String, bot: String) -> MediaReader {
        MediaReader(
            scope: ["bot", computer, bot],
            image: { _, item in await media.image(item: item) },
            info: { await media.info(item: $0) },
            save: { await media.save(item: $0, to: $1) }
        )
    }

    /// Pictures this phone keeps for a message on its way, read from their files.
    static let local = MediaReader(scope: ["local"]) { _, item in
        await Task.detached {
            let url = item.source.map { URL(fileURLWithPath: $0) }
            let size = url.flatMap { try? $0.resourceValues(forKeys: [.fileSizeKey]).fileSize } ?? 0
            guard let url, size > 0, size <= 16 << 20, let bytes = try? Data(contentsOf: url) else {
                return MobileImage(bytes: Data(), reason: "This phone’s copy is gone")
            }
            return MobileImage(bytes: bytes, reason: nil)
        }.value
    }

    func key(message: String, item: MobileMedia) -> String {
        let source = item.source.map { $0.utf8.count > 256 ? "\($0.utf8.count):\($0.hashValue)" : $0 } ?? ""
        // A bot's file is the same picture in every message that shows it.
        let parts = scope + [item.path != nil ? "" : message, item.index.map(String.init) ?? "", source, item.path ?? ""]
        return parts.map { "\($0.utf8.count):\($0)" }.joined()
    }
}

func localPicture(_ path: String) -> MobileMedia {
    MobileMedia(kind: .picture, name: "Photo", index: nil, source: path, path: nil, url: nil, mime: nil, size: nil, note: nil)
}

/// Whether a picture covers the screen. Its cover makes the chat under it disappear for SwiftUI, which isn't leaving the
/// chat: the composer keeps what was picked and what was heard.
@MainActor enum PictureCover {
    static var open = false
}

/// A picture decoded at most `max` pixels on its longer side, so a large photo never takes the memory of its full size.
func decodePicture(_ bytes: Data, max: Int) -> UIImage? {
    guard let source = CGImageSourceCreateWithData(bytes as CFData, nil),
          let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: max
          ] as CFDictionary) else { return nil }
    return UIImage(cgImage: image)
}

/// A message's pictures and files, in the order the computer gives them. One view for threads and bot chats.
struct MessageMedia: View {
    let items: [MobileMedia]
    let reader: MediaReader
    let message: String
    /// Called once a picture is drawn at its real size, so the transcript can keep its end in view.
    var shown: () -> Void = {}

    var body: some View {
        if !items.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                    switch item.kind {
                    case .link: LinkChip(item: item)
                    case .file: FileChip(reader: reader, item: item)
                    case .picture:
                        if let note = item.note {
                            MediaNote(icon: MousseIcons.image, name: item.name.isEmpty ? "Picture" : item.name, note: note)
                        } else {
                            MediaPicture(reader: reader, message: message, item: item, shown: shown)
                        }
                    }
                }
            }
        }
    }
}

private let chipShape = RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous)

/// A picture in a message: a placeholder while it loads, then the picture at its own shape; tap for full screen.
private struct MediaPicture: View {
    let reader: MediaReader
    let message: String
    let item: MobileMedia
    var shown: () -> Void = {}
    @State private var picture: UIImage?
    @State private var reason: String?
    @State private var retry = 0
    @State private var viewing = false

    private var key: String { reader.key(message: message, item: item) }
    private var name: String { item.name.isEmpty ? "Picture" : item.name }

    var body: some View {
        Group {
            if let picture {
                let ratio = min(2.4, max(0.5, picture.size.width / max(1, picture.size.height)))
                Button {
                    PictureCover.open = true
                    viewing = true
                } label: {
                    Image(uiImage: picture).resizable().scaledToFill()
                        .frame(width: ratio >= 1 ? 260 : 260 * ratio, height: ratio >= 1 ? 260 / ratio : 260)
                        .clipShape(RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous))
                        .overlay(RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous).stroke(MousseColor.line, lineWidth: 1))
                }
                .buttonStyle(.plain)
                .accessibilityLabel(name)
                .accessibilityHint("Opens the picture")
                .fullScreenCover(isPresented: $viewing, onDismiss: { PictureCover.open = false }) {
                    PictureViewer(picture: picture, name: name, sharper: {
                        let reply = await reader.image(message, item)
                        guard reply.reason == nil else { return nil }
                        let bytes = reply.bytes
                        return await Task.detached(priority: .userInitiated) { decodePicture(bytes, max: 2560) }.value
                    }) { viewing = false }
                }
            } else if let reason {
                Button { retry += 1 } label: {
                    HStack(spacing: 10) {
                        IconView(icon: MousseIcons.refresh, size: 18)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(name).font(MousseType.subhead).foregroundStyle(MousseColor.text).lineLimit(1)
                            Text("Can’t load · \(reason) · Tap to try again").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    .padding(12)
                    .frame(maxWidth: 320, alignment: .leading)
                    .background(MousseColor.sunken, in: chipShape)
                }
                .buttonStyle(.plain)
                .accessibilityHint("Tries to load the picture again")
            } else {
                RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous).fill(MousseColor.skeleton)
                    .frame(width: 220, height: 150)
                    .overlay(IconView(icon: MousseIcons.image, size: 22, color: MousseColor.textMuted))
                    .accessibilityElement()
                    .accessibilityLabel("Loading picture…")
            }
        }
        .task(id: "\(key)/\(retry)") {
            if let cached = threadPictures.object(forKey: key as NSString) {
                picture = cached
                shown()
                return
            }
            reason = nil
            let reply = await reader.image(message, item)
            guard !Task.isCancelled else { return }
            if let problem = reply.reason { reason = problem; return }
            let key = self.key
            let bytes = reply.bytes
            let decoded = await Task.detached(priority: .userInitiated) { cachePicture(bytes, key: key) }.value
            guard !Task.isCancelled else { return }
            guard let decoded else {
                reason = "Can’t be read"
                return
            }
            picture = decoded
            shown()
        }
        .onDisappear { if !viewing { picture = nil } }
    }
}

/// A picture or file the phone can't read: its name and why, so the message still says what was there.
private struct MediaNote: View {
    let icon: MousseIcon
    let name: String
    let note: String

    var body: some View {
        HStack(spacing: 10) {
            IconView(icon: icon, size: 18)
            VStack(alignment: .leading, spacing: 2) {
                Text(name).font(MousseType.subhead).foregroundStyle(MousseColor.text).lineLimit(1)
                Text(note).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(12)
        .frame(maxWidth: 320, alignment: .leading)
        .background(MousseColor.sunken, in: chipShape)
        .accessibilityElement(children: .combine)
    }
}

/// A web picture: never loaded by itself (that tells its server who read the chat), so it opens in the browser.
private struct LinkChip: View {
    let item: MobileMedia
    @Environment(\.openURL) private var openURL

    var body: some View {
        if let address = item.url, let url = URL(string: address) {
            let host = url.host ?? ""
            Button { openURL(url) } label: {
                HStack(spacing: 10) {
                    IconView(icon: MousseIcons.link, size: 18, color: MousseColor.accentText)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(item.name.isEmpty ? host : item.name).font(MousseType.subhead).foregroundStyle(MousseColor.text).lineLimit(1)
                        Text("Web picture · \(host) · Opens in your browser").font(MousseType.footnote)
                            .foregroundStyle(MousseColor.textSecondary).lineLimit(2).fixedSize(horizontal: false, vertical: true)
                    }
                }
                .padding(12)
                .frame(maxWidth: 320, alignment: .leading)
                .background(MousseColor.sunken, in: chipShape)
            }
            .buttonStyle(.plain)
            .accessibilityHint("Opens in your browser")
        }
    }
}

/// A file ready to hand to the share sheet.
private struct SavedFile: Identifiable {
    let id = UUID()
    let url: URL
}

/// A file: its name, type and size, with Save when the computer can send it.
private struct FileChip: View {
    let reader: MediaReader
    let item: MobileMedia
    @State private var info: MobileFileInfo?
    @State private var status: String?
    @State private var saving = false
    @State private var saved: SavedFile?

    private var canSave: Bool { item.note == nil && item.path != nil && reader.save != nil }

    private var line: String {
        if let status { return status }
        if let note = item.note { return note }
        if let reason = info?.reason { return reason }
        let mime = info.flatMap { $0.mime.isEmpty ? nil : $0.mime } ?? item.mime
        let size = info.flatMap { $0.reason == nil ? $0.size : nil } ?? item.size
        return [fileType(item.name, mime: mime), size.map(fileSize)].compactMap { $0 }.joined(separator: " · ")
    }

    var body: some View {
        Button { save() } label: {
            HStack(spacing: 10) {
                IconView(icon: MousseIcons.file, size: 18)
                VStack(alignment: .leading, spacing: 2) {
                    Text(item.name).font(MousseType.subhead).foregroundStyle(MousseColor.text).lineLimit(1).truncationMode(.middle)
                    Text(line).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary).lineLimit(2)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if canSave {
                    Spacer(minLength: 10)
                    if saving { Spinner(size: 16, color: MousseColor.accent) }
                    else { IconView(icon: MousseIcons.arrowDown, size: 18, color: MousseColor.accentText) }
                }
            }
            .padding(12)
            .frame(maxWidth: 320, alignment: .leading)
            .background(MousseColor.sunken, in: chipShape)
        }
        .buttonStyle(.plain)
        .disabled(!canSave || saving)
        .accessibilityHint(canSave ? "Saves the file" : "")
        .task(id: item.path) {
            guard canSave, let read = reader.info else { return }
            let result = await read(item)
            if !Task.isCancelled { info = result }
        }
        .sheet(item: $saved, onDismiss: { saved.map { try? FileManager.default.removeItem(at: $0.url.deletingLastPathComponent()) } }) { file in
            ShareSheet(items: [file.url])
        }
    }

    private func save() {
        guard canSave, let write = reader.save else { return }
        saving = true
        status = "Saving…"
        Task {
            let folder = FileManager.default.temporaryDirectory.appendingPathComponent("exports/\(UUID().uuidString)", isDirectory: true)
            try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let safe = item.name.replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: ":", with: "_")
            let target = folder.appendingPathComponent(safe.isEmpty ? "file" : safe)
            let result = await write(item, target.path)
            saving = false
            if let reason = result.reason {
                status = reason
                try? FileManager.default.removeItem(at: folder)
            } else {
                status = "Ready · \(fileSize(result.size))"
                saved = SavedFile(url: target)
            }
        }
    }
}

/// The system share sheet, which offers Save to Files and the apps that open the file.
private struct ShareSheet: UIViewControllerRepresentable {
    let items: [Any]
    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: items, applicationActivities: nil)
    }
    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}

/// What kind of file it is, in a word: its extension, else its type.
func fileType(_ name: String, mime: String?) -> String? {
    if let dot = name.lastIndex(of: "."), name.index(after: dot) < name.endIndex {
        let ext = String(name[name.index(after: dot)...])
        if (1...5).contains(ext.count), ext.allSatisfy({ $0.isLetter || $0.isNumber }) { return ext.uppercased() }
    }
    guard let subtype = mime?.split(separator: "/").last, !subtype.isEmpty, subtype != "octet-stream" else { return nil }
    return subtype.uppercased()
}
