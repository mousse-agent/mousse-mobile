import SwiftUI
import UIKit

public enum MousseStyle {
    /// A colour that follows light and dark mode, from 0xAARRGGBB values.
    public static func adaptive(light: UInt32, dark: UInt32) -> Color {
        Color(uiColor: uiColor(light: light, dark: dark))
    }

    public static func uiColor(light: UInt32, dark: UInt32) -> UIColor {
        UIColor { traits in
            let argb = traits.userInterfaceStyle == .dark ? dark : light
            return UIColor(
                red: CGFloat((argb >> 16) & 255) / 255,
                green: CGFloat((argb >> 8) & 255) / 255,
                blue: CGFloat(argb & 255) / 255,
                alpha: CGFloat((argb >> 24) & 255) / 255
            )
        }
    }

    /// Desktop's navigation chrome: Geist titles on the canvas, a quiet hairline once content scrolls under it,
    /// and an icon-only back button (the previous title stays for VoiceOver).
    public static func applyChrome() {
        let chrome = uiColor(light: 0xFFF2EDF7, dark: 0xFF000000)
        let text = uiColor(light: 0xFF1A1A1A, dark: 0xFFE6E6E6)
        let line = uiColor(light: 0x141A1A1A, dark: 0x21FFFFFF)
        let back = UIBarButtonItemAppearance()
        back.normal.titleTextAttributes = [.foregroundColor: UIColor.clear]
        back.highlighted.titleTextAttributes = [.foregroundColor: UIColor.clear]
        func make(_ background: UIColor, shadow: UIColor) -> UINavigationBarAppearance {
            let appearance = UINavigationBarAppearance()
            appearance.configureWithOpaqueBackground()
            appearance.backgroundColor = background
            appearance.shadowColor = shadow
            appearance.titleTextAttributes = [
                .foregroundColor: text,
                .font: UIFontMetrics(forTextStyle: .headline).scaledFont(for: UIFont(name: "Geist-SemiBold", size: 17) ?? .boldSystemFont(ofSize: 17)),
            ]
            appearance.largeTitleTextAttributes = [
                .foregroundColor: text,
                .kern: -0.5,
                .font: UIFontMetrics(forTextStyle: .largeTitle).scaledFont(for: UIFont(name: "Geist-SemiBold", size: 32) ?? .boldSystemFont(ofSize: 32)),
            ]
            appearance.backButtonAppearance = back
            return appearance
        }
        let bar = UINavigationBar.appearance()
        bar.standardAppearance = make(chrome, shadow: line)
        bar.compactAppearance = make(chrome, shadow: line)
        // No scroll-edge appearance: UIKit then uses the standard one with a clear background over the canvas. A custom
        // one hides large titles on iOS 26.
        bar.tintColor = text
        UITableView.appearance().backgroundColor = .clear
        UIRefreshControl.appearance().tintColor = uiColor(light: 0xFF8A6CA8, dark: 0xFFA785C7)
    }
}

public struct MousseTypeSpec {
    public let size: CGFloat
    public let weight: Int
    public let lineHeight: CGFloat
    public let tracking: CGFloat

    public init(size: CGFloat, weight: Int, lineHeight: CGFloat, tracking: CGFloat) {
        self.size = size
        self.weight = weight
        self.lineHeight = lineHeight
        self.tracking = tracking
    }
}

/// Desktop's Geist on the phone scale; every size follows Dynamic Type.
extension Font {
    public static func mousse(_ spec: MousseTypeSpec, relativeTo style: Font.TextStyle = .body) -> Font {
        let name = spec.weight >= 600 ? "Geist-SemiBold" : spec.weight >= 500 ? "Geist-Medium" : "Geist-Regular"
        return .custom(name, size: spec.size, relativeTo: style)
    }

    public static func mousseMono(_ spec: MousseTypeSpec) -> Font {
        .custom("GeistMono-Regular", size: spec.size, relativeTo: .body)
    }
}

public enum MousseType {
    public static let largeTitle = Font.mousse(MousseTypeSpecs.largeTitle, relativeTo: .largeTitle)
    public static let title = Font.mousse(MousseTypeSpecs.title, relativeTo: .title2)
    public static let headline = Font.mousse(MousseTypeSpecs.headline, relativeTo: .headline)
    public static let rowTitle = Font.mousse(MousseTypeSpecs.rowTitle, relativeTo: .headline)
    public static let body = Font.mousse(MousseTypeSpecs.body)
    public static let bodyStrong = Font.mousse(MousseTypeSpecs.bodyStrong)
    public static let callout = Font.mousse(MousseTypeSpecs.callout, relativeTo: .callout)
    public static let subhead = Font.mousse(MousseTypeSpecs.subhead, relativeTo: .subheadline)
    public static let footnote = Font.mousse(MousseTypeSpecs.footnote, relativeTo: .footnote)
    public static let caption = Font.mousse(MousseTypeSpecs.caption, relativeTo: .caption)
    public static let code = Font.mousseMono(MousseTypeSpecs.code)
    public static let codeSmall = Font.mousseMono(MousseTypeSpecs.codeSmall)
}

extension View {
    /// The type and line height of a token, with desktop's tracking.
    public func mousseText(_ spec: MousseTypeSpec, relativeTo style: Font.TextStyle = .body) -> some View {
        font(.mousse(spec, relativeTo: style)).lineSpacing(max(0, spec.lineHeight - spec.size * 1.25))
    }

    public func mousseList() -> some View {
        modifier(MousseListStyle())
    }

    /// A detail screen's bar: desktop's chrome with a hairline, always shown and always in the app's light or dark look.
    /// Without it iOS 26 lets the transcript show through and darkens the bar over a dark photo.
    public func mousseDetailBar() -> some View {
        modifier(MousseDetailBar())
    }

    public func mousseKeyboardAnchor(enabled: Bool, scroll: @escaping () -> Void) -> some View {
        onChange(of: enabled) { focused in
            if focused { scroll() }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardDidShowNotification)) { _ in
            if enabled { scroll() }
        }
    }

    /// One quiet raised surface with a hairline, as desktop's grouped rows.
    public func mousseCard(padding: CGFloat = MousseTokens.space4, radius: CGFloat = MousseTokens.radiusCard) -> some View {
        self.padding(padding)
            .background(MousseColor.raised, in: RoundedRectangle(cornerRadius: radius, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: radius, style: .continuous).stroke(MousseColor.lineStrong, lineWidth: 1))
    }

    public func plainRow(top: CGFloat = 4, bottom: CGFloat = 4) -> some View {
        listRowInsets(EdgeInsets(top: top, leading: MousseTokens.space4, bottom: bottom, trailing: MousseTokens.space4))
            .listRowBackground(Color.clear)
            .listRowSeparator(.hidden)
    }
}

private struct MousseDetailBar: ViewModifier {
    @Environment(\.colorScheme) private var scheme

    func body(content: Content) -> some View {
        if #available(iOS 16, *) {
            content
                .toolbarBackground(MousseColor.chrome, for: .navigationBar)
                .toolbarBackground(.visible, for: .navigationBar)
                .toolbarColorScheme(scheme, for: .navigationBar)
        } else {
            content
        }
    }
}

private struct MousseListStyle: ViewModifier {
    func body(content: Content) -> some View {
        if #available(iOS 16, *) {
            content.scrollContentBackground(.hidden)
                .background(MousseColor.canvas)
                .scrollDismissesKeyboard(.interactively)
        } else {
            content.background(MousseColor.canvas)
        }
    }
}

/// A line icon from design/mobile-icons.json, drawn on its 24-unit grid.
public struct MousseIcon {
    public let name: String
    public var stroke: [CGFloat] = []
    public var fill: [CGFloat] = []
    public var circles: [CGFloat] = []
    public var fillCircles: [CGFloat] = []
    public var rects: [CGFloat] = []
    public var fillRects: [CGFloat] = []

    public init(name: String, stroke: [CGFloat] = [], fill: [CGFloat] = [], circles: [CGFloat] = [],
                fillCircles: [CGFloat] = [], rects: [CGFloat] = [], fillRects: [CGFloat] = []) {
        self.name = name
        self.stroke = stroke
        self.fill = fill
        self.circles = circles
        self.fillCircles = fillCircles
        self.rects = rects
        self.fillRects = fillRects
    }

    public static func path(_ ops: [CGFloat]) -> Path {
        var path = Path()
        var i = 0
        while i < ops.count {
            switch Int(ops[i]) {
            case 0: path.move(to: CGPoint(x: ops[i + 1], y: ops[i + 2])); i += 3
            case 1: path.addLine(to: CGPoint(x: ops[i + 1], y: ops[i + 2])); i += 3
            case 2:
                path.addCurve(to: CGPoint(x: ops[i + 5], y: ops[i + 6]),
                              control1: CGPoint(x: ops[i + 1], y: ops[i + 2]),
                              control2: CGPoint(x: ops[i + 3], y: ops[i + 4]))
                i += 7
            default: path.closeSubpath(); i += 1
            }
        }
        return path
    }
}

public struct IconView: View {
    public let icon: MousseIcon
    public var size: CGFloat = 20
    public var color: Color = MousseColor.textSecondary
    public var weight: CGFloat = 1.75

    public init(icon: MousseIcon, size: CGFloat = 20, color: Color = MousseColor.textSecondary, weight: CGFloat = 1.75) {
        self.icon = icon
        self.size = size
        self.color = color
        self.weight = weight
    }

    public var body: some View {
        Canvas { context, canvas in
            let unit = min(canvas.width, canvas.height) / 24
            context.scaleBy(x: unit, y: unit)
            let line = StrokeStyle(lineWidth: weight, lineCap: .round, lineJoin: .round)
            if !icon.stroke.isEmpty { context.stroke(MousseIcon.path(icon.stroke), with: .color(color), style: line) }
            if !icon.fill.isEmpty { context.fill(MousseIcon.path(icon.fill), with: .color(color)) }
            for i in stride(from: 0, to: icon.circles.count, by: 3) {
                let c = icon.circles
                context.stroke(Path(ellipseIn: CGRect(x: c[i] - c[i + 2], y: c[i + 1] - c[i + 2], width: c[i + 2] * 2, height: c[i + 2] * 2)),
                               with: .color(color), style: line)
            }
            for i in stride(from: 0, to: icon.fillCircles.count, by: 3) {
                let c = icon.fillCircles
                context.fill(Path(ellipseIn: CGRect(x: c[i] - c[i + 2], y: c[i + 1] - c[i + 2], width: c[i + 2] * 2, height: c[i + 2] * 2)),
                             with: .color(color))
            }
            for i in stride(from: 0, to: icon.rects.count, by: 5) {
                let r = icon.rects
                context.stroke(Path(roundedRect: CGRect(x: r[i], y: r[i + 1], width: r[i + 2], height: r[i + 3]), cornerRadius: r[i + 4]),
                               with: .color(color), style: line)
            }
            for i in stride(from: 0, to: icon.fillRects.count, by: 5) {
                let r = icon.fillRects
                context.fill(Path(roundedRect: CGRect(x: r[i], y: r[i + 1], width: r[i + 2], height: r[i + 3]), cornerRadius: r[i + 4]),
                             with: .color(color))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// An icon-only button with a 44pt target and a spoken label.
public struct IconButton: View {
    public let icon: MousseIcon
    public let label: String
    public var color: Color = MousseColor.textSecondary
    public var size: CGFloat = 22
    public let action: () -> Void

    public init(icon: MousseIcon, label: String, color: Color = MousseColor.textSecondary, size: CGFloat = 22,
                action: @escaping () -> Void) {
        self.icon = icon
        self.label = label
        self.color = color
        self.size = size
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            IconView(icon: icon, size: size, color: color)
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }
}

public enum ButtonKind { case primary, neutral, quiet, danger }

/// Desktop's buttons: neutral by default, at most one accent-tinted primary.
public struct MousseButtonStyle: ButtonStyle {
    public var kind: ButtonKind = .neutral
    public var full = false
    @Environment(\.isEnabled) private var enabled

    public init(kind: ButtonKind = .neutral, full: Bool = false) {
        self.kind = kind
        self.full = full
    }

    public func makeBody(configuration: Configuration) -> some View {
        let (fill, border, ink): (Color, Color, Color) = {
            switch kind {
            case .primary: return (MousseColor.accentTint, MousseColor.accent.opacity(0.55), MousseColor.accentText)
            case .neutral: return (MousseColor.pressed, .clear, MousseColor.text)
            case .quiet: return (.clear, .clear, MousseColor.textSecondary)
            case .danger: return (MousseColor.danger.opacity(0.12), .clear, MousseColor.danger)
            }
        }()
        return configuration.label
            .font(MousseType.subhead)
            .foregroundStyle(ink)
            .lineLimit(1)
            .padding(.horizontal, MousseTokens.space4)
            .frame(maxWidth: full ? .infinity : nil, minHeight: 44)
            .background(fill, in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous).stroke(border, lineWidth: 1))
            .opacity(enabled ? (configuration.isPressed ? 0.7 : 1) : 0.45)
            .contentShape(Rectangle())
    }
}

/// A soft-filled field with a hairline and its label above.
public struct MousseField<Field: View>: View {
    public let label: String
    @ViewBuilder public let field: () -> Field

    public init(label: String, @ViewBuilder field: @escaping () -> Field) {
        self.label = label
        self.field = field
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(label).font(MousseType.caption).foregroundStyle(MousseColor.textSecondary).padding(.leading, 4)
            field()
                .font(MousseType.body)
                .foregroundStyle(MousseColor.text)
                .padding(.horizontal, 14)
                .frame(minHeight: 48)
                .background(MousseColor.raised, in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous).stroke(MousseColor.lineStrong, lineWidth: 1))
        }
    }
}

/// A soft-filled, borderless search field with a leading icon, the hint in the placeholder colour, and Clear while
/// there is text.
public struct SearchField: View {
    public let label: String
    @Binding public var text: String

    public init(label: String, text: Binding<String>) {
        self.label = label
        _text = text
    }

    public var body: some View {
        HStack(spacing: 8) {
            IconView(icon: MousseIcons.search, size: 17, color: MousseColor.textMuted)
            ZStack(alignment: .leading) {
                if text.isEmpty {
                    Text(label).font(MousseType.body).foregroundStyle(MousseColor.placeholder).lineLimit(1)
                        .accessibilityHidden(true)
                }
                TextField("", text: $text)
                    .font(MousseType.body).foregroundStyle(MousseColor.text).tint(MousseColor.accent)
                    .textInputAutocapitalization(.never).disableAutocorrection(true)
                    .submitLabel(.search)
                    .accessibilityLabel(label)
            }
            if !text.isEmpty {
                IconButton(icon: MousseIcons.close, label: "Clear", size: 16) { text = "" }
                    .frame(width: 32, height: 32)
            }
        }
        .padding(.horizontal, 12)
        .frame(minHeight: 44)
        .background(MousseColor.pressed, in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
    }
}

public enum Tone: CaseIterable {
    case neutral, running, success, warning, danger, needsYou, accent

    public var color: Color {
        switch self {
        case .neutral: return MousseColor.textSecondary
        case .running: return MousseColor.running
        case .success: return MousseColor.success
        case .warning: return MousseColor.warning
        case .danger: return MousseColor.danger
        case .needsYou: return MousseColor.needsYou
        case .accent: return MousseColor.accentText
        }
    }
}

public struct StatusChip: View {
    public let text: String
    public let tone: Tone

    public init(text: String, tone: Tone) {
        self.text = text
        self.tone = tone
    }

    public var body: some View {
        HStack(spacing: 5) {
            Circle().fill(tone.color).frame(width: 6, height: 6)
            Text(text).font(MousseType.caption).foregroundStyle(tone.color).lineLimit(1)
        }
        .padding(.leading, 7).padding(.trailing, 9).padding(.vertical, 3)
        .background(tone.color.opacity(0.12), in: Capsule())
        .accessibilityElement(children: .combine)
    }
}

public struct IconTile: View {
    public let icon: MousseIcon
    public var color: Color = MousseColor.accentText
    public var size: CGFloat = 36

    public init(icon: MousseIcon, color: Color = MousseColor.accentText, size: CGFloat = 36) {
        self.icon = icon
        self.color = color
        self.size = size
    }

    public var body: some View {
        IconView(icon: icon, size: size * 0.55, color: color)
            .frame(width: size, height: size)
            .background(color.opacity(0.13), in: RoundedRectangle(cornerRadius: size * 0.28, style: .continuous))
    }
}

public struct Chevron: View {
    public init() {}

    public var body: some View { IconView(icon: MousseIcons.chevronRight, size: 17, color: MousseColor.textMuted.opacity(0.7)) }
}

/// Empty, offline and error states: an icon tile, a title, one line, and at most one action.
public struct StateView<Art: View>: View {
    public let icon: MousseIcon
    public let title: String
    public var message: String? = nil
    public var tone: Tone = .neutral
    public var action: String? = nil
    public var perform: () -> Void = {}
    @ViewBuilder public var art: () -> Art

    public init(icon: MousseIcon, title: String, message: String? = nil, tone: Tone = .neutral, action: String? = nil,
                perform: @escaping () -> Void = {}, @ViewBuilder art: @escaping () -> Art) {
        self.icon = icon
        self.title = title
        self.message = message
        self.tone = tone
        self.action = action
        self.perform = perform
        self.art = art
    }

    public var body: some View {
        VStack(spacing: 0) {
            if Art.self == EmptyView.self {
                IconView(icon: icon, size: 24, color: tone.color)
                    .frame(width: 52, height: 52)
                    .background(tone.color.opacity(0.12), in: RoundedRectangle(cornerRadius: 16, style: .continuous))
            } else {
                art()
            }
            Text(title).font(MousseType.headline).foregroundStyle(MousseColor.text)
                .multilineTextAlignment(.center).padding(.top, 16)
            if let message {
                Text(message).font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
                    .multilineTextAlignment(.center).frame(maxWidth: 320).padding(.top, 6)
            }
            if let action {
                Button(action, action: perform).buttonStyle(MousseButtonStyle()).padding(.top, 16)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, 24).padding(.vertical, 32)
    }
}

extension StateView where Art == EmptyView {
    public init(icon: MousseIcon, title: String, message: String? = nil, tone: Tone = .neutral, action: String? = nil, perform: @escaping () -> Void = {}) {
        self.init(icon: icon, title: title, message: message, tone: tone, action: action, perform: perform) { EmptyView() }
    }
}

/// Placeholder rows while a list loads; still when Reduce Motion is on.
public struct SkeletonRows: View {
    public var count = 6
    public var leading = true
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var dim = false

    public init(count: Int = 6, leading: Bool = true) {
        self.count = count
        self.leading = leading
    }

    public var body: some View {
        VStack(spacing: 0) {
            ForEach(0..<count, id: \.self) { index in
                HStack(spacing: 12) {
                    if leading { RoundedRectangle(cornerRadius: 10).fill(MousseColor.skeleton).frame(width: 36, height: 36) }
                    VStack(alignment: .leading, spacing: 9) {
                        Capsule().fill(MousseColor.skeleton).frame(width: index.isMultiple(of: 2) ? 110 : 84, height: 10)
                        Capsule().fill(MousseColor.skeleton).frame(height: 13).padding(.trailing, index.isMultiple(of: 3) ? 40 : 90)
                    }
                    Spacer(minLength: 0)
                }
                .padding(.vertical, 14)
            }
        }
        .opacity(dim ? 0.55 : 1)
        .onAppear {
            guard !reduceMotion else { return }
            withAnimation(.easeInOut(duration: 0.9).repeatForever(autoreverses: true)) { dim = true }
        }
        .accessibilityLabel("Loading")
    }
}

/// A small spinner, still when Reduce Motion is on.
public struct Spinner: View {
    public var size: CGFloat = 14
    public var color: Color = MousseColor.running
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    public init(size: CGFloat = 14, color: Color = MousseColor.running) {
        self.size = size
        self.color = color
    }

    public var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 60, paused: reduceMotion)) { context in
            let angle = reduceMotion ? 0 : context.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 0.9) / 0.9 * 360
            ZStack {
                Circle().stroke(color.opacity(0.22), lineWidth: size * 0.14)
                Circle().trim(from: 0, to: 0.3).stroke(color, style: StrokeStyle(lineWidth: size * 0.14, lineCap: .round))
                    .rotationEffect(.degrees(angle - 90))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// Desktop's live-step dots: three dots on a 1.2s cycle.
public struct WorkingDots: View {
    public var color: Color = MousseColor.accent
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    public init(color: Color = MousseColor.accent) {
        self.color = color
    }

    public var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 12, paused: reduceMotion)) { context in
            let phase = Int(context.date.timeIntervalSinceReferenceDate / 0.4) % 3
            HStack(spacing: 3) {
                ForEach(0..<3, id: \.self) { index in
                    Circle().fill(color.opacity(reduceMotion || index == phase ? 1 : 0.35)).frame(width: 5, height: 5)
                }
            }
        }
        .frame(height: 18)
        .accessibilityHidden(true)
    }
}

public struct SectionLabel: View {
    public let text: String

    public init(text: String) {
        self.text = text
    }

    public var body: some View {
        Text(text).font(MousseType.caption).foregroundStyle(MousseColor.textSecondary)
            .padding(.leading, 4).accessibilityAddTraits(.isHeader)
    }
}

/// The accent gradient behind a ready send button, as desktop's --gradient-accent.
public let sendGradient = LinearGradient(colors: [MousseColor.sendStart, MousseColor.sendEnd], startPoint: .topLeading, endPoint: .bottomTrailing)
