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
                Text(error)
                Button("Try again") { reload += 1 }
            } else if let files {
                if files.isEmpty { Text("This folder is empty.").foregroundStyle(.secondary) }
                ForEach(files, id: \.path) { file in
                    NavigationLink {
                        if file.directory {
                            WorkspaceFilesView(workspace: workspace, path: file.path, title: file.name)
                        } else {
                            WorkspaceFileView(workspace: workspace, file: file)
                        }
                    } label: {
                        Label(file.name, systemImage: file.directory ? "folder" : "doc")
                    }
                }
            } else {
                ProgressView("Loading files…")
            }
        }
        .mousseList()
        .navigationTitle(title)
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
                Text(error).padding()
            } else if let text {
                WorkspaceTextView(text: text)
            } else if let image {
                Image(uiImage: image).resizable().scaledToFit().accessibilityLabel(file.name)
            } else {
                ProgressView("Opening file…")
            }
        }
        .navigationTitle(file.name)
        .navigationBarTitleDisplayMode(.inline)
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

private struct WorkspaceTextView: UIViewRepresentable {
    let text: String

    func makeUIView(context: Context) -> UITextView {
        let view = UITextView()
        view.font = .monospacedSystemFont(ofSize: 13, weight: .regular)
        view.textColor = .label
        view.backgroundColor = .systemBackground
        view.isEditable = false
        view.isSelectable = true
        view.textContainerInset = UIEdgeInsets(top: 12, left: 12, bottom: 12, right: 12)
        view.text = text
        return view
    }

    func updateUIView(_ view: UITextView, context: Context) {}
}
