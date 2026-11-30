import ImageIO
import SwiftUI
import UIKit

struct WorkspaceFilesView: View {
    let workspace: MobileWorkspace
    var path = ""
    var title = "Files"
    @State private var files: [WorkspaceEntry]?
    @State private var error: String?
    @State private var reload = 0

    var body: some View {
        List {
            if let error {
                StateView(icon: MousseIcons.folder, title: error, tone: .danger, action: "Try again") { reload += 1 }.plainRow()
            } else if let files {
                if files.isEmpty { StateView(icon: MousseIcons.folder, title: "This folder is empty.").plainRow() }
                Section {
                    ForEach(files, id: \.path) { file in
                        NavigationLink {
                            if file.directory {
                                WorkspaceFilesView(workspace: workspace, path: file.path, title: file.name)
                            } else {
                                WorkspaceFileView(workspace: workspace, file: file)
                            }
                        } label: {
                            HStack(spacing: 12) {
                                IconTile(icon: file.directory ? MousseIcons.folder : MousseIcons.file,
                                         color: file.directory ? MousseColor.accentText : MousseColor.textSecondary, size: 32)
                                Text(file.name).font(MousseType.callout).foregroundStyle(MousseColor.text).lineLimit(2)
                            }
                            .padding(.vertical, 2)
                        }
                        .listRowBackground(MousseColor.raised)
                        .listRowSeparatorTint(MousseColor.line)
                    }
                }
            } else {
                SkeletonRows(count: 8).plainRow()
            }
        }
        .listStyle(.insetGrouped)
        .mousseList()
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .mousseDetailBar()
        .task(id: reload) {
            error = nil
            do { files = try await workspace.files(path: path) }
            catch let WorkspaceError.Call(_, message) { error = message }
            catch { if !Task.isCancelled { self.error = "Couldn’t open this folder." } }
        }
    }
}

private struct WorkspaceFileView: View {
    let workspace: MobileWorkspace
    let file: WorkspaceEntry
    @State private var text: String?
    @State private var image: UIImage?
    @State private var error: String?

    var body: some View {
        Group {
            if let error {
                StateView(icon: MousseIcons.file, title: error, tone: .danger)
            } else if let text {
                WorkspaceTextView(text: text).ignoresSafeArea(edges: .bottom)
            } else if let image {
                ZoomableImage(image: image).accessibilityLabel(file.name)
            } else {
                SkeletonRows(count: 10, leading: false).padding(.horizontal, 16)
                Spacer()
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .background(text == nil ? MousseColor.canvas : MousseColor.sunken)
        .navigationTitle(file.name)
        .navigationBarTitleDisplayMode(.inline)
        .mousseDetailBar()
        .task(id: file.path) {
            do {
                switch try await workspace.preview(path: file.path) {
                case let .text(content):
                    text = content
                case let .image(bytes):
                    let thumbnail = await Task.detached { () -> CGImage? in
                        guard let source = CGImageSourceCreateWithData(bytes as CFData, nil) else { return nil }
                        return CGImageSourceCreateThumbnailAtIndex(source, 0, [
                            kCGImageSourceCreateThumbnailFromImageAlways: true,
                            kCGImageSourceCreateThumbnailWithTransform: true,
                            kCGImageSourceThumbnailMaxPixelSize: 2048,
                        ] as CFDictionary)
                    }.value
                    if let thumbnail { image = UIImage(cgImage: thumbnail) }
                    else { error = "Couldn’t display this image." }
                }
            } catch let WorkspaceError.Call(_, message) { error = message }
            catch { if !Task.isCancelled { self.error = "Couldn’t open this file." } }
        }
    }
}

/// Large text files in a native text view, in Geist Mono on the code surface.
private struct WorkspaceTextView: UIViewRepresentable {
    let text: String

    func makeUIView(context: Context) -> UITextView {
        let view = UITextView()
        let base = UIFont(name: "GeistMono-Regular", size: 13.5) ?? .monospacedSystemFont(ofSize: 13.5, weight: .regular)
        view.font = UIFontMetrics(forTextStyle: .body).scaledFont(for: base)
        view.adjustsFontForContentSizeCategory = true
        view.textColor = MousseStyle.uiColor(light: 0xFF1A1A1A, dark: 0xFFE6E6E6)
        view.backgroundColor = MousseStyle.uiColor(light: 0xFFEFECF2, dark: 0xFF0D0D0D)
        view.isEditable = false
        view.isSelectable = true
        view.textContainerInset = UIEdgeInsets(top: 14, left: 12, bottom: 24, right: 12)
        view.attributedText = numbered(text, font: view.font ?? base)
        return view
    }

    /// Each line after its number in a muted gutter, as on Android; a wrapped line continues past the gutter.
    private func numbered(_ text: String, font: UIFont) -> NSAttributedString {
        let lines = text.components(separatedBy: "\n")
        let digits = String(lines.count).count
        let gap = "  "
        let gutter = (String(repeating: "0", count: digits) + gap as NSString).size(withAttributes: [.font: font]).width
        let paragraph = NSMutableParagraphStyle()
        paragraph.headIndent = gutter
        let body: [NSAttributedString.Key: Any] = [
            .font: font, .paragraphStyle: paragraph,
            .foregroundColor: MousseStyle.uiColor(light: 0xFF1A1A1A, dark: 0xFFE6E6E6),
        ]
        var number = body
        number[.foregroundColor] = MousseStyle.uiColor(light: 0x8C1A1A1A, dark: 0x80E6E6E6)
        let out = NSMutableAttributedString()
        for (index, line) in lines.enumerated() {
            let label = String(index + 1)
            out.append(NSAttributedString(string: String(repeating: " ", count: digits - label.count) + label + gap, attributes: number))
            out.append(NSAttributedString(string: index + 1 < lines.count ? line + "\n" : line, attributes: body))
        }
        return out
    }

    func updateUIView(_ view: UITextView, context: Context) {}
}
