import SwiftUI
import UIKit

/// What a link chip shows: an icon for the kind of place, the link's words (or the place's own name), and how that
/// place stands now, as desktop's thread chip does. A quiet chip is a place the phone can't open; it still answers a tap.
public struct LinkChipLook: Equatable {
    public let icon: MousseIcon
    public let label: String
    public var status: String? = nil
    public var tone: Tone = .neutral
    public var quiet = false

    public init(icon: MousseIcon, label: String, status: String? = nil, tone: Tone = .neutral, quiet: Bool = false) {
        self.icon = icon
        self.label = label
        self.status = status
        self.tone = tone
        self.quiet = quiet
    }

    public static func == (a: LinkChipLook, b: LinkChipLook) -> Bool {
        a.icon.name == b.icon.name && a.label == b.label && a.status == b.status && a.tone == b.tone && a.quiet == b.quiet
    }
}

/**
 * A link in a message, drawn as a chip under its text (SwiftUI text can't hold a button, so the chip sits under the
 * reply): one tap opens it; a long press offers Open, Copy link and Share. At least 44pt tall, as wide as the text.
 */
public struct LinkChip: View {
    public let look: LinkChipLook
    public let href: String
    public let open: () -> Void

    public init(look: LinkChipLook, href: String, open: @escaping () -> Void) {
        self.look = look
        self.href = href
        self.open = open
    }

    public var body: some View {
        let ink = look.quiet ? MousseColor.textSecondary : MousseColor.accentText
        Button(action: open) {
            HStack(spacing: 8) {
                IconView(icon: look.icon, size: 16, color: ink)
                Text(look.label).font(MousseType.subhead).foregroundStyle(ink).lineLimit(1)
                Spacer(minLength: 4)
                if let status = look.status {
                    HStack(spacing: 4) {
                        Circle().fill(look.tone.color).frame(width: 6, height: 6)
                        Text(status).font(MousseType.caption).foregroundStyle(look.tone.color).lineLimit(1)
                    }
                }
            }
            .padding(.horizontal, 12)
            .frame(minHeight: 44)
            .background(look.quiet ? MousseColor.pressed : MousseColor.accentTint,
                        in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .contextMenu {
            Button { open() } label: { Text("Open") }
            Button { UIPasteboard.general.string = href } label: { Text("Copy link") }
            Button { shareLink(href) } label: { Text("Share") }
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel([look.label, look.status].compactMap { $0 }.joined(separator: ", "))
        .accessibilityAddTraits(.isLink)
        .accessibilityAction(named: "Copy link") { UIPasteboard.general.string = href }
        .accessibilityAction(named: "Share") { shareLink(href) }
    }
}

/// The system share sheet for one address, over whatever screen is on top.
public func shareLink(_ href: String) {
    let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        .first { $0.activationState == .foregroundActive }
    guard var top = scene?.windows.first(where: \.isKeyWindow)?.rootViewController else { return }
    while let shown = top.presentedViewController { top = shown }
    let share = UIActivityViewController(activityItems: [href], applicationActivities: nil)
    share.popoverPresentationController?.sourceView = top.view
    top.present(share, animated: true)
}
