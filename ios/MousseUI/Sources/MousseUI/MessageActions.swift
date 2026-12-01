import SwiftUI
import UIKit

/// One action of a bar or its overflow menu: an icon, the words for it, and what it does.
public struct BarAction {
    public let icon: MousseIcon
    public let label: String
    public var enabled: Bool
    public let action: () -> Void

    public init(icon: MousseIcon, label: String, enabled: Bool = true, action: @escaping () -> Void) {
        self.icon = icon
        self.label = label
        self.enabled = enabled
        self.action = action
    }
}

/// The `⋯` button of a bar: its less common actions in a menu.
public struct OverflowActions: View {
    let actions: [BarAction]
    var color: Color

    public init(actions: [BarAction], color: Color = MousseColor.text) {
        self.actions = actions
        self.color = color
    }

    public var body: some View {
        if !actions.isEmpty {
            Menu {
                ForEach(actions.indices, id: \.self) { index in
                    let action = actions[index]
                    Button(action: action.action) {
                        Label { Text(action.label) } icon: { Image(uiImage: action.icon.image()) }
                    }
                    .disabled(!action.enabled)
                }
            } label: {
                IconView(icon: MousseIcons.more, size: 22, color: color)
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel("More")
        }
    }
}

/// The quoted message above the composer's field while you reply: who wrote it, a line of it, and close.
public struct ReplyPreviewBar: View {
    public let title: String
    public let snippet: String
    let onClose: () -> Void

    public init(title: String, snippet: String, onClose: @escaping () -> Void) {
        self.title = title
        self.snippet = snippet
        self.onClose = onClose
    }

    public var body: some View {
        HStack(spacing: 0) {
            IconView(icon: MousseIcons.reply, size: 16, color: MousseColor.accentText)
                .padding(.leading, 11)
            VStack(alignment: .leading, spacing: 1) {
                Text(title).font(MousseType.caption).foregroundStyle(MousseColor.accentText).lineLimit(1)
                Text(snippet).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary).lineLimit(2)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.leading, 6).padding(.vertical, 4)
            .accessibilityElement(children: .combine)
            IconButton(icon: MousseIcons.close, label: "Cancel reply", size: 18, action: onClose)
        }
        .overlay(alignment: .leading) {
            Capsule().fill(MousseColor.accent).frame(width: 3).padding(.vertical, 2)
        }
        .padding(.leading, 10).padding(.trailing, 2).padding(.top, 6)
    }
}

/// A reply's quote in the transcript: who was quoted (when known) and a line of it. A tap goes to the quoted message.
public struct ReplyQuote: View {
    public let title: String?
    public let snippet: String
    let onClick: (() -> Void)?

    public init(title: String?, snippet: String, onClick: (() -> Void)? = nil) {
        self.title = title
        self.snippet = snippet
        self.onClick = onClick
    }

    public var body: some View {
        if let onClick {
            Button(action: onClick) { quote }
                .buttonStyle(.plain)
                .accessibilityHint("Shows the quoted message")
        } else {
            quote
        }
    }

    private var quote: some View {
        HStack(alignment: .top, spacing: 6) {
            IconView(icon: MousseIcons.reply, size: 14, color: MousseColor.accentText).padding(.top, 2)
            VStack(alignment: .leading, spacing: 1) {
                if let title {
                    Text(title).font(MousseType.caption).foregroundStyle(MousseColor.accentText).lineLimit(1)
                }
                Text(snippet).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary).lineLimit(3)
                    .multilineTextAlignment(.leading)
            }
        }
        .padding(.leading, 13).padding(.trailing, 10).padding(.vertical, 6)
        .background(MousseColor.pressed)
        .overlay(alignment: .leading) { Rectangle().fill(MousseColor.accent).frame(width: 3) }
        .clipShape(RoundedRectangle(cornerRadius: MousseTokens.radiusSmall, style: .continuous))
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}

/// What the phone's voice reads: which message, pause or go on, and stop.
public struct SpeechBar: View {
    public let title: String
    public let speaking: Bool
    let onPauseResume: () -> Void
    let onStop: () -> Void

    public init(title: String, speaking: Bool, onPauseResume: @escaping () -> Void, onStop: @escaping () -> Void) {
        self.title = title
        self.speaking = speaking
        self.onPauseResume = onPauseResume
        self.onStop = onStop
    }

    public var body: some View {
        HStack(spacing: 0) {
            IconView(icon: MousseIcons.speaker, size: 18, color: MousseColor.accentText)
            VStack(alignment: .leading, spacing: 1) {
                Text(speaking ? "Reading aloud" : "Paused").font(MousseType.caption).foregroundStyle(MousseColor.textSecondary)
                Text(title).font(MousseType.subhead).foregroundStyle(MousseColor.text).lineLimit(1)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.leading, 10)
            .accessibilityElement(children: .combine)
            IconButton(icon: speaking ? MousseIcons.pause : MousseIcons.play, label: speaking ? "Pause" : "Resume",
                       color: MousseColor.text, action: onPauseResume)
            IconButton(icon: MousseIcons.close, label: "Stop reading", color: MousseColor.text, action: onStop)
        }
        .padding(.leading, MousseTokens.space4).padding(.trailing, 4)
        .frame(minHeight: 52)
        .background(MousseColor.chrome)
    }
}

/// How far a message moves before a swipe counts as Reply.
private let replyDistance: CGFloat = 64

/// A message that a swipe to the right quotes in a reply: it follows the finger, a reply arrow shows behind it, a haptic
/// tick says the swipe counts, and letting go past it calls `onReply`. A swipe to the left is left to the screen (a bot
/// chat's panel), one that starts on something scrolling sideways (a code block, a table) scrolls that, and one from the
/// screen's left edge goes back.
public struct SwipeToReply<Content: View>: View {
    let enabled: Bool
    let onReply: () -> Void
    let content: Content
    @State private var offset: CGFloat = 0
    @State private var ticked = false

    public init(enabled: Bool, onReply: @escaping () -> Void, @ViewBuilder content: () -> Content) {
        self.enabled = enabled
        self.onReply = onReply
        self.content = content()
    }

    public var body: some View {
        let shown = min(max(offset / replyDistance, 0), 1)
        ZStack(alignment: .leading) {
            if offset > 1 {
                IconView(icon: MousseIcons.reply, size: 18, color: MousseColor.text)
                    .frame(width: 32, height: 32)
                    .background(Circle().fill(MousseColor.pressed))
                    .scaleEffect(0.6 + 0.4 * shown)
                    .opacity(shown)
                    .accessibilityHidden(true)
            }
            content.offset(x: offset)
        }
        .background(ReplySwipeArea(enabled: enabled, moved: moved, ended: ended))
    }

    private func moved(_ x: CGFloat) {
        // It moves less than the finger past the mark, as a pull does.
        let pulled = max(x, 0) * 0.6
        let next = pulled < replyDistance ? pulled : replyDistance + (pulled - replyDistance) * 0.25
        offset = next
        if !ticked && next >= replyDistance {
            ticked = true
            UIImpactFeedbackGenerator(style: .light).impactOccurred()
        }
        if ticked && next < replyDistance * 0.8 { ticked = false }
    }

    private func ended() {
        if ticked { onReply() }
        ticked = false
        withAnimation(.easeOut(duration: 0.18)) { offset = 0 }
    }
}

/// The area a swipe to reply starts in, and the swipe's recognizer. As with the detail panel's swipe, the recognizer
/// sits on the window and takes only touches inside this view.
private struct ReplySwipeArea: UIViewRepresentable {
    let enabled: Bool
    let moved: (CGFloat) -> Void
    let ended: () -> Void

    func makeUIView(context: Context) -> ReplySwipeAnchor {
        let view = ReplySwipeAnchor()
        view.isUserInteractionEnabled = false
        view.backgroundColor = .clear
        update(view)
        return view
    }

    func updateUIView(_ view: ReplySwipeAnchor, context: Context) {
        update(view)
    }

    private func update(_ view: ReplySwipeAnchor) {
        view.enabled = enabled
        view.moved = moved
        view.ended = ended
    }

    static func dismantleUIView(_ view: ReplySwipeAnchor, coordinator: ()) {
        view.detach()
    }
}

final class ReplySwipeAnchor: UIView, UIGestureRecognizerDelegate {
    var enabled = true
    var moved: (CGFloat) -> Void = { _ in }
    var ended: () -> Void = {}
    private lazy var pan: UIPanGestureRecognizer = {
        let pan = UIPanGestureRecognizer(target: self, action: #selector(panned(_:)))
        pan.delegate = self
        pan.cancelsTouchesInView = false
        pan.delaysTouchesBegan = false
        pan.delaysTouchesEnded = false
        return pan
    }()
    private weak var host: UIWindow?

    override func didMoveToWindow() {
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

    func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        guard enabled, window != nil, !isHidden, bounds.contains(touch.location(in: self)) else { return false }
        // The system's edge swipe goes back.
        if touch.location(in: window).x < 24 { return false }
        var view = touch.view
        while let current = view {
            if current is UITextView || current is UITextField { return false }
            if let scroll = current as? UIScrollView, scroll.contentSize.width > scroll.bounds.width + 1 { return false }
            view = current.superview
        }
        return true
    }

    override func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
        guard gestureRecognizer === pan else { return true }
        let velocity = pan.velocity(in: window)
        return enabled && velocity.x > 0 && abs(velocity.x) > abs(velocity.y) * 1.5
    }

    func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer,
                           shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }

    @objc private func panned(_ recognizer: UIPanGestureRecognizer) {
        switch recognizer.state {
        case .began, .changed: moved(recognizer.translation(in: window).x)
        case .ended, .cancelled, .failed: ended()
        default: break
        }
    }
}

extension View {
    /// A message row that a long press selects, and a tap adds to or takes out of the selection while one is open. The
    /// caller draws the selected band across the screen (`plainRow(background:)`).
    @ViewBuilder public func selectableMessage(selected: Bool, selecting: Bool, enabled: Bool = true,
                                               onSelect: @escaping () -> Void) -> some View {
        if enabled {
            contentShape(Rectangle())
                // While selecting, a tap anywhere on the message picks it, links and buttons included.
                .highPriorityGesture(TapGesture().onEnded { onSelect() }, including: selecting ? .all : .subviews)
                .onLongPressGesture(minimumDuration: 0.45) {
                    UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                    onSelect()
                }
                .accessibilityAddTraits(selected ? .isSelected : [])
                .accessibilityAction(named: selected ? "Unselect message" : "Select message", onSelect)
        } else {
            self
        }
    }
}

/// One message's words with the system's selection handles across all its paragraphs and code. It opens with them all
/// selected; its menu adds Reply with quote, which hands `onQuote` only the selected words.
public struct SelectableText: View {
    let text: NSAttributedString
    let onQuote: (String) -> Void
    @State private var height: CGFloat = 1

    public init(_ text: NSAttributedString, onQuote: @escaping (String) -> Void) {
        self.text = text
        self.onQuote = onQuote
    }

    public var body: some View {
        GeometryReader { box in
            SelectableTextView(text: text, width: box.size.width, onQuote: onQuote) { measured in
                if abs(measured - height) > 0.5 { height = measured }
            }
            // The words wrap at the width given, never at their own one-line width.
            .frame(width: box.size.width, height: height, alignment: .topLeading)
        }
        .frame(height: height)
    }
}

private struct SelectableTextView: UIViewRepresentable {
    let text: NSAttributedString
    let width: CGFloat
    let onQuote: (String) -> Void
    let measured: (CGFloat) -> Void

    func makeCoordinator() -> QuoteMenu { QuoteMenu() }

    func makeUIView(context: Context) -> QuoteTextView {
        let view = QuoteTextView()
        view.isEditable = false
        view.isSelectable = true
        view.isScrollEnabled = false
        view.backgroundColor = .clear
        view.textContainerInset = .zero
        view.textContainer.lineFragmentPadding = 0
        view.dataDetectorTypes = []
        view.tintColor = UIColor(MousseColor.accent)
        view.delegate = context.coordinator
        view.attributedText = text
        view.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        view.setContentHuggingPriority(.defaultLow, for: .horizontal)
        return view
    }

    func updateUIView(_ view: QuoteTextView, context: Context) {
        if !view.attributedText.isEqual(to: text) { view.attributedText = text }
        view.onQuote = onQuote
        guard width > 0 else { return }
        let height = ceil(view.sizeThatFits(CGSize(width: width, height: .greatestFiniteMagnitude)).height)
        DispatchQueue.main.async { measured(height) }
    }
}

/// The text view's menu: the system's (Copy, Select All…) with Reply with quote after its edit actions.
private final class QuoteMenu: NSObject, UITextViewDelegate {
    @available(iOS 16.0, *)
    func textView(_ textView: UITextView, editMenuForTextIn range: NSRange, suggestedActions: [UIMenuElement]) -> UIMenu? {
        guard range.length > 0, let view = textView as? QuoteTextView else { return UIMenu(children: suggestedActions) }
        let reply = UIAction(title: "Reply with quote", image: MousseIcons.reply.image(size: 20)) { [weak view] _ in
            view?.replyWithQuote(nil)
        }
        var children = suggestedActions
        let edit = children.firstIndex { ($0 as? UIMenu)?.identifier == .standardEdit }
        children.insert(reply, at: edit.map { $0 + 1 } ?? 0)
        return UIMenu(children: children)
    }
}

final class QuoteTextView: UITextView {
    var onQuote: (String) -> Void = { _ in }
    private var shown = false

    override func didMoveToWindow() {
        super.didMoveToWindow()
        guard window != nil, !shown else { return }
        shown = true
        // Opened on purpose: the words come up selected, with their handles.
        DispatchQueue.main.async { [weak self] in
            guard let self, self.window != nil else { return }
            self.becomeFirstResponder()
            self.selectedRange = NSRange(location: 0, length: self.attributedText.length)
        }
    }

    @discardableResult override func becomeFirstResponder() -> Bool {
        let became = super.becomeFirstResponder()
        // Before iOS 16 the menu takes its extra items from the shared menu controller.
        if #unavailable(iOS 16.0) {
            if became {
                UIMenuController.shared.menuItems = [UIMenuItem(title: "Reply with quote", action: #selector(replyWithQuote(_:)))]
            }
        }
        return became
    }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        if action == #selector(replyWithQuote(_:)) { return selectedRange.length > 0 }
        return super.canPerformAction(action, withSender: sender)
    }

    @objc func replyWithQuote(_ sender: Any?) {
        let range = selectedRange
        guard range.length > 0, NSMaxRange(range) <= attributedText.length else { return }
        let words = (attributedText.string as NSString).substring(with: range)
        selectedRange = NSRange(location: range.location, length: 0)
        _ = resignFirstResponder()
        onQuote(words)
    }
}

/// The system share sheet with `text`, over whatever screen is on top.
public func shareText(_ text: String) {
    let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        .first { $0.activationState == .foregroundActive }
    guard var top = scene?.windows.first(where: \.isKeyWindow)?.rootViewController else { return }
    while let shown = top.presentedViewController { top = shown }
    let share = UIActivityViewController(activityItems: [text], applicationActivities: nil)
    share.popoverPresentationController?.sourceView = top.view
    top.present(share, animated: true)
}
