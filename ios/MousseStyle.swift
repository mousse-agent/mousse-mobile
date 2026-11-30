import SwiftUI

enum MousseStyle {
    static let inset: CGFloat = 16
    static let gap: CGFloat = 8
    static let cardRadius: CGFloat = 12
    static let bubbleRadius: CGFloat = 16

    static let canvas = adaptive(light: 0xF4EEF8, dark: 0x000000)
    static let raised = adaptive(light: 0xEBE3F2, dark: 0x121212)
    static let bubble = adaptive(light: 0xFFFFFF, dark: 0x1C1C1C)
    static let accent = adaptive(light: 0x63448B, dark: 0xC5A7D9)

    private static func adaptive(light: UInt32, dark: UInt32) -> Color {
        Color(uiColor: UIColor { traits in
            let rgb = traits.userInterfaceStyle == .dark ? dark : light
            return UIColor(
                red: CGFloat((rgb >> 16) & 255) / 255,
                green: CGFloat((rgb >> 8) & 255) / 255,
                blue: CGFloat(rgb & 255) / 255,
                alpha: 1
            )
        })
    }
}

extension View {
    func mousseList() -> some View {
        modifier(MousseListStyle())
    }
}

private struct MousseListStyle: ViewModifier {
    func body(content: Content) -> some View {
        if #available(iOS 16, *) {
            content.scrollContentBackground(.hidden)
                .background(MousseStyle.canvas)
                .scrollDismissesKeyboard(.interactively)
        } else {
            content.background(MousseStyle.canvas)
        }
    }
}
