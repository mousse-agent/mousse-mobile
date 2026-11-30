import SwiftUI
import UIKit

/// Copies text and shows Copied with a check for two seconds, as the desktop does. At rest it is desktop's quiet copy
/// icon in a 44pt target.
public struct CopyButton: View {
    public let label: String
    public let text: () async -> String?
    @State private var copied = false
    @State private var resetting: Task<Void, Never>?

    public init(_ label: String = "Copy", text: @escaping () async -> String?) {
        self.label = label
        self.text = text
    }

    public init(_ label: String = "Copy", text: String) {
        self.init(label) { text }
    }

    public var body: some View {
        Button {
            Task { @MainActor in
                guard let value = await text() else { return }
                UIPasteboard.general.string = value
                copied = true
                // Each copy restarts the two seconds.
                resetting?.cancel()
                resetting = Task { @MainActor in
                    try? await Task.sleep(nanoseconds: 2_000_000_000)
                    if !Task.isCancelled { copied = false }
                }
            }
        } label: {
            HStack(spacing: 5) {
                IconView(icon: copied ? MousseIcons.check : MousseIcons.copy, size: 17,
                         color: copied ? MousseColor.success : MousseColor.textMuted)
                if copied {
                    Text("Copied").font(MousseType.caption).foregroundStyle(MousseColor.success).lineLimit(1).fixedSize()
                }
            }
            .padding(.horizontal, 12)
            // A full 44pt target: SwiftUI takes taps only inside the frame, so the frame itself is 44pt.
            .frame(minWidth: 44, minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(copied ? "Copied" : label)
    }
}
