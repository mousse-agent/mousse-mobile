import SwiftUI
import UIKit

/// A detail panel (docs/phone-bot-panel.md): a bot's panel now, a thread's info next. On iPhone it is a pushed page, so
/// the system's Back and edge swipe close it. It opens from the screen's top bar and by a swipe to the left that starts
/// anywhere on the screen's swipe area; a swipe to the right on the panel closes it. Anything that scrolls sideways
/// (code blocks, tables, the section tabs, a zoomed picture) keeps its touches, and an up-or-down drag stays a scroll.
public struct DetailPanelSwipe: UIViewRepresentable {
    public enum Way { case opens, closes }
    let way: Way
    let action: () -> Void

    public init(way: Way, action: @escaping () -> Void) {
        self.way = way
        self.action = action
    }

    public func makeUIView(context: Context) -> SwipeAnchorView {
        let view = SwipeAnchorView()
        view.isUserInteractionEnabled = false
        view.backgroundColor = .clear
        view.leftward = way == .opens
        view.onSwipe = action
        return view
    }

    public func updateUIView(_ view: SwipeAnchorView, context: Context) {
        view.leftward = way == .opens
        view.onSwipe = action
    }

    public static func dismantleUIView(_ view: SwipeAnchorView, coordinator: ()) {
        view.detach()
    }
}

/// Marks the area a detail-panel swipe may start in, and owns the swipe's recognizer. The recognizer sits on the window
/// (a view behind the content gets no touches) and takes only touches inside this view's frame.
public final class SwipeAnchorView: UIView, UIGestureRecognizerDelegate {
    var leftward = true
    var onSwipe: () -> Void = {}
    private lazy var pan: UIPanGestureRecognizer = {
        let pan = UIPanGestureRecognizer(target: self, action: #selector(panned(_:)))
        pan.delegate = self
        pan.cancelsTouchesInView = false
        pan.delaysTouchesBegan = false
        pan.delaysTouchesEnded = false
        return pan
    }()
    private weak var host: UIWindow?

    override public func didMoveToWindow() {
        super.didMoveToWindow()
        if host !== window {
            detach()
            host = window
            window?.addGestureRecognizer(pan)
        }
    }

    func detach() {
        host?.removeGestureRecognizer(pan)
        host = nil
    }

    public func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        guard window != nil, !isHidden else { return false }
        let point = touch.location(in: self)
        guard bounds.contains(point) else { return false }
        // The system's own edge swipe goes back; the panel's close swipe leaves it alone.
        if !leftward, touch.location(in: window).x < 24 { return false }
        var view = touch.view
        while let current = view {
            if current is UITextView || current is UITextField { return false }
            if let scroll = current as? UIScrollView, scroll.contentSize.width > scroll.bounds.width + 1 { return false }
            view = current.superview
        }
        return true
    }

    override public func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
        guard gestureRecognizer === pan else { return true }
        let velocity = pan.velocity(in: window)
        return abs(velocity.x) > abs(velocity.y) * 1.5 && (leftward ? velocity.x < 0 : velocity.x > 0)
    }

    public func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer,
                                  shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }

    @objc private func panned(_ recognizer: UIPanGestureRecognizer) {
        guard recognizer.state == .ended else { return }
        let travel = recognizer.translation(in: window).x * (leftward ? -1 : 1)
        let speed = recognizer.velocity(in: window).x * (leftward ? -1 : 1)
        // As far as a third of a thumb, or a flick, and still going the same way.
        if speed > -50, travel > 60 || speed > 500 { onSwipe() }
    }
}

extension View {
    /// The area a detail panel's swipe starts in: a swipe to the left here calls `open`.
    public func detailPanelSwipe(_ way: DetailPanelSwipe.Way, perform action: @escaping () -> Void) -> some View {
        background(DetailPanelSwipe(way: way, action: action))
    }
}

/// A section switcher under a panel's bar: text tabs, each a full 44pt target, scrolling sideways when they don't fit.
public struct SectionTabs: View {
    let sections: [String]
    @Binding var selected: Int

    public init(sections: [String], selected: Binding<Int>) {
        self.sections = sections
        _selected = selected
    }

    public var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 2) {
                ForEach(Array(sections.enumerated()), id: \.offset) { index, title in
                    let chosen = index == selected
                    Button { selected = index } label: {
                        Text(title).font(MousseType.subhead)
                            .foregroundStyle(chosen ? MousseColor.text : MousseColor.textSecondary)
                            .lineLimit(1)
                            .padding(.horizontal, 12).padding(.vertical, 8)
                            .background {
                                if chosen {
                                    Capsule().fill(MousseColor.pressed).selectedBand(Capsule())
                                }
                            }
                            .frame(minHeight: 44)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(chosen ? [.isSelected, .isButton] : .isButton)
                }
            }
            .padding(.horizontal, MousseTokens.space2)
        }
    }
}

/// A share of something: its name, "62% left", a bar, and a quiet line under it (when it resets). A share left warns as
/// it falls; a share used (`rising`) warns as it climbs.
public struct UsageBar: View {
    let label: String
    let share: Int
    var detail: String?
    var word: String
    var rising: Bool

    public init(label: String, share: Int, detail: String? = nil, word: String = "left", rising: Bool = false) {
        self.label = label
        self.share = share
        self.detail = detail
        self.word = word
        self.rising = rising
    }

    public var body: some View {
        let value = min(max(share, 0), 100)
        let low = rising ? 100 - value : value
        let ink = low <= 10 ? MousseColor.danger : low <= 30 ? MousseColor.warning : MousseColor.accent
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(label).font(MousseType.rowTitle).foregroundStyle(MousseColor.text).lineLimit(1)
                Spacer(minLength: 8)
                Text("\(value)% \(word)").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
            }
            GeometryReader { geometry in
                ZStack(alignment: .leading) {
                    Capsule().fill(MousseColor.sunken)
                    Capsule().fill(ink).frame(width: geometry.size.width * CGFloat(value) / 100)
                }
            }
            .frame(height: 6)
            .padding(.top, 8)
            if let detail {
                Text(detail).font(MousseType.caption).foregroundStyle(MousseColor.textMuted).padding(.top, 6)
            }
        }
        .padding(.horizontal, MousseTokens.space4).padding(.vertical, 12)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(label), \(value)% \(word)" + (detail.map { ", \($0)" } ?? ""))
    }
}

/// A row in a tree (a thread and its children): indented by its depth, the indent stops growing after four levels; an
/// open-close button when it may have children, and the row itself opens it. Every target is at least 44pt.
public struct TreeRow<Detail: View, Trailing: View>: View {
    let title: String
    let depth: Int
    var dot: Color?
    var expanded: Bool?
    var onExpand: (() -> Void)?
    var onOpen: (() -> Void)?
    var detail: () -> Detail
    var trailing: () -> Trailing

    public init(title: String, depth: Int, dot: Color? = nil, expanded: Bool? = nil, onExpand: (() -> Void)? = nil,
                onOpen: (() -> Void)? = nil, @ViewBuilder detail: @escaping () -> Detail,
                @ViewBuilder trailing: @escaping () -> Trailing) {
        self.title = title
        self.depth = depth
        self.dot = dot
        self.expanded = expanded
        self.onExpand = onExpand
        self.onOpen = onOpen
        self.detail = detail
        self.trailing = trailing
    }

    public var body: some View {
        HStack(spacing: 0) {
            if let expanded, let onExpand {
                IconButton(icon: expanded ? MousseIcons.chevronDown : MousseIcons.chevronRight,
                           label: expanded ? "Hide what \(title) started" : "Show what \(title) started",
                           size: 17, action: onExpand)
            } else {
                Color.clear.frame(width: MousseTokens.space3, height: 1)
            }
            HStack(spacing: 10) {
                if let dot { Circle().fill(dot).frame(width: 8, height: 8) }
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(MousseType.rowTitle).foregroundStyle(MousseColor.text).lineLimit(2)
                        .multilineTextAlignment(.leading)
                    detail()
                }
                .padding(.vertical, 10)
                Spacer(minLength: 4)
            }
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(onOpen == nil ? [] : .isButton)
            .accessibilityAction { onOpen?() }
            trailing()
        }
        .frame(minHeight: 52)
        .padding(.leading, 4 + 16 * CGFloat(min(max(depth, 0), 4)))
        .padding(.trailing, MousseTokens.space2)
        .contentShape(Rectangle())
        // The whole row opens it; its own buttons (open-close, Stop) keep their taps.
        .onTapGesture { onOpen?() }
    }
}

extension TreeRow where Trailing == EmptyView {
    public init(title: String, depth: Int, dot: Color? = nil, expanded: Bool? = nil, onExpand: (() -> Void)? = nil,
         onOpen: (() -> Void)? = nil, @ViewBuilder detail: @escaping () -> Detail) {
        self.init(title: title, depth: depth, dot: dot, expanded: expanded, onExpand: onExpand, onOpen: onOpen,
                  detail: detail, trailing: { EmptyView() })
    }
}

/// A hairline between rows of one group.
public struct RowHairline: View {
    var inset: CGFloat

    public init(inset: CGFloat = MousseTokens.space4) {
        self.inset = inset
    }

    public var body: some View {
        Rectangle().fill(MousseColor.line).frame(height: 1).padding(.leading, inset)
    }
}
