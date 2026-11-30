import SwiftUI
import UIKit

/// Copies text and shows a check for two seconds, as the desktop does.
struct CopyButton: View {
    let label: String
    let text: () async -> String?
    @State private var copied = false
    @State private var resetting: Task<Void, Never>?

    init(_ label: String = "Copy", text: @escaping () async -> String?) {
        self.label = label
        self.text = text
    }

    init(_ label: String = "Copy", text: String) {
        self.init(label) { text }
    }

    var body: some View {
        Button {
            Task { @MainActor in
                guard let value = await text() else { return }
                UIPasteboard.general.string = value
                copied = true
                resetting?.cancel()
                resetting = Task { @MainActor in
                    try? await Task.sleep(nanoseconds: 2_000_000_000)
                    if !Task.isCancelled { copied = false }
                }
            }
        } label: {
            Label(copied ? "Copied" : label, systemImage: copied ? "checkmark" : "doc.on.doc")
                .font(.caption)
        }
        .buttonStyle(.borderless)
        .accessibilityLabel(copied ? "Copied" : label)
    }
}
