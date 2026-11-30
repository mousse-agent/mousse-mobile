import SwiftUI
import UIKit

/*
 * The home's building blocks, on the design tokens: a title bar, filter chips, chat-style rows with a round avatar,
 * an unread badge, the Archived row, the floating New button, the bottom tabs and a selection bar. Screens compose
 * these; none of them knows about computers or the core.
 */

/// The home's top bar: the app's name large on the left, actions on the right (Settings last, at the top right).
struct HomeTitleBar<Actions: View>: View {
    let title: String
    @ViewBuilder var actions: () -> Actions

    var body: some View {
        HStack(spacing: 0) {
            Text(title)
                .font(.mousse(MousseTypeSpec(size: 26, weight: 600, lineHeight: 32, tracking: -0.5), relativeTo: .largeTitle))
                .tracking(-0.5)
                .foregroundStyle(MousseColor.text)
                .lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityAddTraits(.isHeader)
            actions()
        }
        .padding(.leading, MousseTokens.space4 + 4).padding(.trailing, 4).padding(.top, 6).padding(.bottom, 2)
        .frame(minHeight: 56)
        .background(MousseColor.canvas.ignoresSafeArea(edges: .top))
    }
}

/// One filter: a label, an optional count, and whether it is the one applied.
struct FilterChip: Identifiable {
    let key: String
    let label: String
    var count: Int? = nil
    var id: String { key }
}

/// A row of filter chips that scrolls sideways; the applied one is filled with the accent tint.
struct FilterChipRow: View {
    let chips: [FilterChip]
    let selected: String
    let onSelect: (String) -> Void

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView(.horizontal, showsIndicators: false) {
                chipRow
            }
            // A filter chosen off screen (a project from a deep link) scrolls into view, so the row shows what's on.
            .onAppear {
                guard selected != chips.first?.key else { return }
                DispatchQueue.main.async { proxy.scrollTo(selected) }
            }
            .onChange(of: selected) { key in withAnimation { proxy.scrollTo(key) } }
        }
    }

    private var chipRow: some View {
        HStack(spacing: MousseTokens.space2) {
            ForEach(chips) { chip in
                let on = chip.key == selected
                Button { onSelect(chip.key) } label: {
                    HStack(spacing: 6) {
                        Text(chip.label).font(MousseType.subhead)
                            .foregroundStyle(on ? MousseColor.accentText : MousseColor.textSecondary).lineLimit(1)
                        if let count = chip.count, count > 0 {
                            Text(compactCount(count)).font(MousseType.caption)
                                .foregroundStyle(on ? MousseColor.accentText : MousseColor.textMuted)
                        }
                    }
                    .padding(.horizontal, 14).padding(.vertical, 7)
                    .frame(minHeight: 34)
                    .background(Capsule().fill(on ? MousseColor.accentTint : Color.clear))
                    .overlay(Capsule().stroke(on ? Color.clear : MousseColor.lineStrong, lineWidth: 1))
                    .contentShape(Capsule())
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(on ? [.isSelected] : [])
                .id(chip.key)
            }
        }
        .padding(.horizontal, MousseTokens.space4)
        .padding(.vertical, 1)
    }
}

func compactCount(_ count: Int) -> String { count > 999 ? "999+" : String(count) }

/// One of desktop's six project hues.
func projectHue(_ hue: Int) -> Color {
    switch ((hue % 6) + 6) % 6 {
    case 0: return MousseColor.hue1
    case 1: return MousseColor.hue2
    case 2: return MousseColor.hue3
    case 3: return MousseColor.hue4
    case 4: return MousseColor.hue5
    default: return MousseColor.hue6
    }
}

/// A project's round avatar: its monogram in its hue on a soft tint of it. With no project, a dashed ring around a
/// folder, as desktop marks threads outside any project.
struct ProjectAvatar: View {
    let monogram: String
    let hue: Int?
    var size: CGFloat = 48

    var body: some View {
        if let hue, !monogram.isEmpty {
            let ink = projectHue(hue)
            // Fixed size: the monogram is art in a fixed circle, not text that grows with Dynamic Type.
            Text(monogram)
                .font(.custom("Geist-SemiBold", fixedSize: size * 0.34))
                .foregroundStyle(ink)
                .lineLimit(1)
                .minimumScaleFactor(0.6)
                .frame(width: size, height: size)
                .background(Circle().fill(ink.opacity(0.16)))
                .accessibilityHidden(true)
        } else {
            IconView(icon: MousseIcons.folder, size: size * 0.42, color: MousseColor.textMuted)
                .frame(width: size, height: size)
                .overlay(Circle().inset(by: 1).stroke(MousseColor.lineStrong, style: StrokeStyle(lineWidth: 1.2, dash: [4, 3])))
                .accessibilityHidden(true)
        }
    }
}

/// An unread count in the accent, or a dot when there is no number to show.
struct UnreadBadge: View {
    var count: Int? = nil

    var body: some View {
        if let count, count > 0 {
            Text(compactCount(count))
                .font(.mousse(MousseTypeSpec(size: 12, weight: 600, lineHeight: 16, tracking: 0), relativeTo: .caption))
                .foregroundStyle(MousseColor.onAccent)
                .lineLimit(1)
                .padding(.horizontal, 6)
                .frame(minWidth: 20, minHeight: 20)
                .background(Capsule().fill(MousseColor.accent))
        } else {
            Circle().fill(MousseColor.accent).frame(width: 10, height: 10).accessibilityLabel("Unread")
        }
    }
}

/// A chat-style row: a round avatar, the title in bold with the time on its right, one line under it with an optional
/// status mark, and pin and unread marks on the right. Long-press selects it; a selected row is a filled band.
/// A dimmed row is unavailable.
struct ChatRow<Avatar: View, Line: View, Trailing: View>: View {
    let title: String
    var time: String? = nil
    var timeAccent = false
    var label: String? = nil
    var dimmed = false
    var selected = false
    let onClick: () -> Void
    var onLongClick: (() -> Void)? = nil
    @ViewBuilder let avatar: () -> Avatar
    @ViewBuilder let line: () -> Line
    @ViewBuilder let trailing: () -> Trailing

    var body: some View {
        let hasLine = Line.self != EmptyView.self || Trailing.self != EmptyView.self
        HStack(spacing: MousseTokens.space3 + 2) {
            ZStack(alignment: .bottomTrailing) {
                avatar()
                if selected {
                    IconView(icon: MousseIcons.check, size: 12, color: MousseColor.onAccent, weight: 2.6)
                        .frame(width: 20, height: 20)
                        .background(Circle().fill(MousseColor.accent))
                        .overlay(Circle().stroke(MousseColor.canvas, lineWidth: 2))
                }
            }
            .opacity(dimmed ? 0.55 : 1)
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: MousseTokens.space2) {
                    Text(title).font(MousseType.rowTitle).foregroundStyle(MousseColor.text).lineLimit(1)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    if let time {
                        Text(time).font(MousseType.caption)
                            .foregroundStyle(timeAccent ? MousseColor.accentText : MousseColor.textMuted).lineLimit(1)
                            .fixedSize()
                    }
                }
                if hasLine {
                    HStack(spacing: MousseTokens.space2) {
                        HStack(spacing: 0) { line() }.frame(maxWidth: .infinity, alignment: .leading)
                        trailing()
                    }
                }
            }
            .opacity(dimmed ? 0.55 : 1)
        }
        .padding(.horizontal, MousseTokens.space4).padding(.vertical, 10)
        .frame(maxWidth: .infinity, minHeight: 76, alignment: .leading)
        .background(selected ? MousseColor.accentTint : Color.clear)
        .contentShape(Rectangle())
        .onTapGesture(perform: onClick)
        .modifier(LongPress(action: onLongClick))
        .accessibilityElement(children: .combine)
        .accessibilityLabel(label.map { Text($0) } ?? Text(title))
        .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction { onClick() }
    }
}

/// Long-press with the system's haptic, and the same as a named VoiceOver action.
private struct LongPress: ViewModifier {
    let action: (() -> Void)?

    func body(content: Content) -> some View {
        if let action {
            content
                .onLongPressGesture(minimumDuration: 0.45) {
                    UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                    action()
                }
                .accessibilityAction(named: "Select", action)
        } else {
            content
        }
    }
}

/// The quiet second line of a row: muted text that ends in an ellipsis.
struct RowLine: View {
    let text: String
    var color: Color = MousseColor.textSecondary

    var body: some View {
        Text(text).font(MousseType.callout).foregroundStyle(color).lineLimit(1).truncationMode(.tail)
    }
}

/// WhatsApp's Archived row: a box icon, the word, and how many are in it.
struct ArchivedRow: View {
    let count: Int
    let onClick: () -> Void

    var body: some View {
        Button(action: onClick) {
            HStack(spacing: MousseTokens.space3 + 2) {
                IconView(icon: MousseIcons.archive, size: 22, color: MousseColor.textSecondary).frame(width: 48)
                Text("Archived").font(MousseType.rowTitle).foregroundStyle(MousseColor.text)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Text(compactCount(count)).font(MousseType.caption).foregroundStyle(MousseColor.textMuted)
            }
            .padding(.horizontal, MousseTokens.space4).padding(.vertical, 8)
            .frame(minHeight: 52)
            .contentShape(Rectangle())
        }
        .buttonStyle(PressedRowStyle())
        .accessibilityLabel("Archived, \(count)")
    }
}

/// A full-width row button that shades while pressed.
struct PressedRowStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.background(configuration.isPressed ? MousseColor.pressed : Color.clear)
    }
}

/// The floating New button: the one accent-filled action on the screen, lit like the send button.
struct MousseFab: View {
    let icon: MousseIcon
    let label: String
    let onClick: () -> Void

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 18, style: .continuous)
        Button(action: onClick) {
            ZStack {
                shape.fill(sendGradient)
                    .shadow(color: MousseColor.sendGlow, radius: 8, x: 0, y: 3)
                shape.fill(LinearGradient(stops: [
                    .init(color: MousseColor.sendSheen, location: 0), .init(color: MousseColor.sendSheenMid, location: 0.3),
                    .init(color: .clear, location: 0.6),
                ], startPoint: .top, endPoint: .bottom))
                // The inset light along the top edge.
                GeometryReader { box in
                    Path { path in
                        path.move(to: CGPoint(x: box.size.width * 0.22, y: 0.75))
                        path.addLine(to: CGPoint(x: box.size.width * 0.78, y: 0.75))
                    }
                    .stroke(MousseColor.sendEdgeTop, lineWidth: 1)
                }
                IconView(icon: icon, size: 26, color: MousseColor.onAccent, weight: 2.1)
            }
            .frame(width: 58, height: 58)
            .contentShape(shape)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }
}

/// One bottom tab: its icon, its word, and an optional count.
struct HomeTab: Identifiable {
    let key: String
    let label: String
    let icon: MousseIcon
    var badge: Int = 0
    var id: String { key }
}

/// The bottom tabs: icon over word, the current tab's icon in a lit pill, counts as small accent badges.
struct BottomTabs: View {
    let tabs: [HomeTab]
    let selected: String
    let onSelect: (String) -> Void

    var body: some View {
        VStack(spacing: 0) {
            Hairline()
            HStack(spacing: 0) {
                ForEach(tabs) { tab in
                    let on = tab.key == selected
                    Button { onSelect(tab.key) } label: {
                        VStack(spacing: 4) {
                            ZStack(alignment: .topTrailing) {
                                IconView(icon: tab.icon, size: 22, color: on ? MousseColor.accentText : MousseColor.textSecondary,
                                         weight: on ? 2 : 1.75)
                                    .frame(width: 60, height: 32)
                                    .background(Group { if on { LitSurface(shape: Capsule(), fill: MousseColor.accentTint, kind: .pill) } })
                                if tab.badge > 0 {
                                    UnreadBadge(count: tab.badge).padding(.trailing, 6).offset(x: 10, y: -4)
                                }
                            }
                            Text(tab.label)
                                .font(.mousse(MousseTypeSpec(size: 12, weight: on ? 600 : 400, lineHeight: 16, tracking: 0), relativeTo: .caption))
                                .foregroundStyle(on ? MousseColor.text : MousseColor.textSecondary)
                                .lineLimit(1)
                        }
                        .padding(.vertical, 2)
                        .frame(maxWidth: .infinity)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(tab.badge > 0 ? "\(tab.label), \(tab.badge)" : tab.label)
                    .accessibilityAddTraits(on ? [.isButton, .isSelected] : .isButton)
                }
            }
            .padding(.top, 8).padding(.bottom, 6)
        }
        // Like the system tab bar, the tabs grow only a little with Dynamic Type.
        .dynamicTypeSize(...DynamicTypeSize.xLarge)
        .background(MousseColor.chrome.ignoresSafeArea(edges: .bottom))
    }
}

/// The bar that replaces the title while rows are selected: close, how many, and the actions.
struct SelectionBar<Actions: View>: View {
    let count: Int
    let onClose: () -> Void
    @ViewBuilder var actions: () -> Actions

    var body: some View {
        HStack(spacing: 0) {
            IconButton(icon: MousseIcons.close, label: "Clear selection", color: MousseColor.text, action: onClose)
            Text("\(count) selected").font(MousseType.headline).foregroundStyle(MousseColor.text)
                .frame(maxWidth: .infinity, alignment: .leading).padding(.leading, 4)
            actions()
        }
        .padding(.horizontal, 4)
        .frame(minHeight: 64)
        .background(MousseColor.chrome.ignoresSafeArea(edges: .top))
    }
}

/// A thin meter for a share left (0 to 100): the accent while there is room, amber when low, red when nearly out.
struct ShareMeter: View {
    let left: Double

    var body: some View {
        let ink = left <= 10 ? MousseColor.danger : left <= 25 ? MousseColor.warning : MousseColor.accent
        GeometryReader { box in
            ZStack(alignment: .leading) {
                Capsule().fill(MousseColor.pressed)
                Capsule().fill(ink).frame(width: box.size.width * CGFloat(min(max(left / 100, 0), 1)))
            }
        }
        .frame(height: 6)
        .accessibilityHidden(true)
    }
}

/// A branded empty state: the Mousse mark on a soft accent glow, a title, one line and one action.
struct BrandEmpty<Art: View>: View {
    let title: String
    let message: String?
    var action: String? = nil
    var onAction: () -> Void = {}
    @ViewBuilder var art: () -> Art
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        StateView(icon: MousseIcons.mousse, title: title, message: message, action: action, perform: onAction) {
            ZStack {
                Circle().fill(RadialGradient(colors: [MousseColor.accent.opacity(scheme == .dark ? 0.32 : 0.22), .clear],
                                             center: .center, startRadius: 0, endRadius: 66))
                if Art.self == EmptyView.self {
                    IconView(icon: MousseIcons.mousse, size: 56, color: MousseColor.accentText, weight: 1.5)
                } else {
                    art()
                }
            }
            .frame(width: 132, height: 132)
        }
    }
}

extension BrandEmpty where Art == EmptyView {
    init(title: String, message: String?, action: String? = nil, onAction: @escaping () -> Void = {}) {
        self.init(title: title, message: message, action: action, onAction: onAction) { EmptyView() }
    }
}

/// A 1pt line in the line colour, optionally inset from the leading edge.
struct Hairline: View {
    var inset: CGFloat = 0

    var body: some View {
        Rectangle().fill(MousseColor.line).frame(height: 1).padding(.leading, inset)
    }
}

/// A search box on the pressed fill: a magnifier, the hint, and Clear while there is text.
struct SearchField: View {
    @Binding var text: String
    let label: String

    var body: some View {
        HStack(spacing: MousseTokens.space2) {
            IconView(icon: MousseIcons.search, size: 17, color: MousseColor.textMuted)
            ZStack(alignment: .leading) {
                if text.isEmpty {
                    Text(label).font(MousseType.body).foregroundStyle(MousseColor.placeholder).lineLimit(1)
                        .accessibilityHidden(true)
                }
                TextField("", text: $text)
                    .font(MousseType.body).foregroundStyle(MousseColor.text)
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

/// A quiet line in a sheet or list: a note, a refusal or a failure.
struct SheetNote: View {
    let text: String
    var tone: Tone = .neutral

    var body: some View {
        Text(text).font(MousseType.callout).foregroundStyle(tone.color)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, MousseTokens.space5).padding(.vertical, MousseTokens.space3)
    }
}

/// Now in Unix milliseconds.
func nowMs(_ date: Date = Date()) -> Int64 { Int64(date.timeIntervalSince1970 * 1000) }

/// Now, ticking every `every` seconds so relative times and "Working 5m" stay right while the screen is open.
struct EveryNow<Content: View>: View {
    var every: TimeInterval = 30
    @ViewBuilder let content: (Int64) -> Content

    var body: some View {
        TimelineView(.periodic(from: Date(), by: every)) { context in content(nowMs(context.date)) }
    }
}

private let shortDate: DateFormatter = {
    let format = DateFormatter()
    format.setLocalizedDateFormatFromTemplate("d MMM")
    return format
}()

private let dayAndTime: DateFormatter = {
    let format = DateFormatter()
    format.dateFormat = "EEE HH:mm"
    return format
}()

private func date(_ ms: Int64) -> Date { Date(timeIntervalSince1970: TimeInterval(ms) / 1000) }

/// Desktop's ages from Unix milliseconds: "now", "5m", "3h", "2d", then a short date.
func ageOf(_ ms: Int64, now: Int64) -> String? {
    guard ms > 0 else { return nil }
    let minutes = (now - ms) / 60_000
    switch minutes {
    case ..<1: return "now"
    case ..<60: return "\(minutes)m"
    case ..<(24 * 60): return "\(minutes / 60)h"
    case ..<(7 * 24 * 60): return "\(minutes / (24 * 60))d"
    default: return shortDate.string(from: date(ms))
    }
}

/// "just now", "5m ago", "3h ago", "2d ago", or "on 3 Dec".
func agoWords(_ ms: Int64, now: Int64) -> String {
    guard let age = ageOf(ms, now: now) else { return "earlier" }
    if age == "now" { return "just now" }
    if age.contains(" ") { return "on \(age)" }
    return "\(age) ago"
}

/// When something happens next, from now: "in 40m", "in 3h", "Mon 09:00".
func untilWords(_ ms: Int64, now: Int64) -> String {
    let minutes = (ms - now) / 60_000
    switch minutes {
    case ..<1: return "now"
    case ..<60: return "in \(minutes)m"
    case ..<(24 * 60):
        let rest = minutes % 60
        return "in \(minutes / 60)h" + (rest >= 5 && minutes < 6 * 60 ? " \(rest)m" : "")
    default: return dayAndTime.string(from: date(ms))
    }
}

/// A duration as desktop words it on a working row: "now", "5m", "1h 20m".
func spanOf(_ fromMs: Int64, now: Int64) -> String {
    let minutes = max(0, (now - fromMs) / 60_000)
    if minutes < 1 { return "now" }
    if minutes < 60 { return "\(minutes)m" }
    if minutes % 60 == 0 { return "\(minutes / 60)h" }
    return "\(minutes / 60)h \(minutes % 60)m"
}
