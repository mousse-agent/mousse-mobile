import SwiftUI

enum MousseStyle {
    static func adaptive(light: UInt32, dark: UInt32) -> Color {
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
    func mousseKeyboardAnchor(enabled: Bool, scroll: @escaping () -> Void) -> some View {
        onChange(of: enabled) { focused in
            if focused { scroll() }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardDidShowNotification)) { _ in
            if enabled { scroll() }
        }
    }

    func mousseList() -> some View {
        modifier(MousseListStyle())
    }
}

private struct MousseListStyle: ViewModifier {
    func body(content: Content) -> some View {
        if #available(iOS 16, *) {
            content.scrollContentBackground(.hidden)
                .background(MousseTokens.canvas)
                .scrollDismissesKeyboard(.interactively)
        } else {
            content.background(MousseTokens.canvas)
        }
    }
}
