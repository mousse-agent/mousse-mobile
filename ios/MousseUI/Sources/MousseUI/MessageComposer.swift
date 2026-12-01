import SwiftUI

/// Desktop's composer on a phone, laid out as WhatsApp's: one raised, rounded field that grows only with the text (up to
/// `maxLines`), and the round `action` (send, stop or done) outside it on the right, as its own circle. `top` sits above
/// the text (attachments waiting to go, a quoted reply), `leading` before it (emoji), `trailing` after it (attach, the
/// microphone, a steer pill) and `bottom` under it (the listening bar while dictating). With no leading item the text
/// starts 16pt in. Focusing it runs desktop's rim glint once.
public struct MessageComposer<Top: View, Leading: View, Trailing: View, Action: View, Bottom: View>: View {
    @Binding var text: String
    let focused: FocusState<Bool>.Binding
    let enabled: Bool
    let placeholder: String
    let maxLines: Int
    /// A hardware keyboard's Escape in the field; returns whether it was used (closing a `/` or `@` list).
    let onEscape: (() -> Bool)?
    let top: Top
    let leading: Leading
    let trailing: Trailing
    let action: Action
    let bottom: Bottom
    /// Focusing it runs the rim glint once from 30% to the middle, then it rests there.
    @State private var glintAt: CGFloat = 0.5
    @MotionStill private var still

    public init(text: Binding<String>, focused: FocusState<Bool>.Binding, enabled: Bool = true,
                placeholder: String = "Message", maxLines: Int = 6, onEscape: (() -> Bool)? = nil,
                @ViewBuilder top: () -> Top, @ViewBuilder leading: () -> Leading,
                @ViewBuilder trailing: () -> Trailing, @ViewBuilder action: () -> Action,
                @ViewBuilder bottom: () -> Bottom) {
        _text = text
        self.focused = focused
        self.enabled = enabled
        self.placeholder = placeholder
        self.maxLines = maxLines
        self.onEscape = onEscape
        self.top = top()
        self.leading = leading()
        self.trailing = trailing()
        self.action = action()
        self.bottom = bottom()
    }

    public var body: some View {
        let shape = RoundedRectangle(cornerRadius: MousseTokens.radiusComposer, style: .continuous)
        HStack(alignment: .bottom, spacing: MousseTokens.composerGap) {
            VStack(spacing: 0) {
                top
                // One line is the circle's height: the icons' targets sit in the rounded ends, the text between them.
                HStack(alignment: .bottom, spacing: 0) {
                    if Leading.self == EmptyView.self {
                        Color.clear.frame(width: MousseTokens.space4, height: 1)
                    } else {
                        HStack(spacing: 0) { leading }.frame(minHeight: MousseTokens.touch)
                    }
                    field
                    if Trailing.self == EmptyView.self {
                        Color.clear.frame(width: MousseTokens.space3, height: 1)
                    } else {
                        HStack(spacing: 0) { trailing }.frame(minHeight: MousseTokens.touch)
                    }
                }
                bottom
            }
            .frame(maxWidth: .infinity)
            .clipShape(shape)
            .lit(shape, kind: .composer, glintAt: glintAt)
            action
        }
        .onChange(of: focused.wrappedValue) { isFocused in
            guard isFocused && !still else { return }
            var snap = Transaction()
            snap.disablesAnimations = true
            withTransaction(snap) { glintAt = 0.3 }
            DispatchQueue.main.async {
                withAnimation(.timingCurve(0.4, 0, 0.2, 1, duration: 0.64)) { glintAt = 0.5 }
            }
        }
    }

    @ViewBuilder private var field: some View {
        let prompt = Text(placeholder).foregroundColor(MousseColor.placeholder)
        Group {
            if #available(iOS 16, *) {
                TextField("", text: $text, prompt: prompt, axis: .vertical).lineLimit(1...max(1, maxLines))
            } else {
                TextField("", text: $text, prompt: prompt)
            }
        }
        .focused(focused)
        .font(MousseType.body)
        .foregroundStyle(MousseColor.text)
        .tint(MousseColor.accent)
        .textInputAutocapitalization(.sentences)
        .escapeKey(onEscape)
        .padding(.vertical, 12)
        .frame(minHeight: MousseTokens.touch)
        .disabled(!enabled)
        .accessibilityLabel(placeholder)
    }
}

private extension View {
    /// Escape on a hardware keyboard (iOS 17 and later).
    @ViewBuilder func escapeKey(_ handle: (() -> Bool)?) -> some View {
        if #available(iOS 17, *), let handle {
            onKeyPress(.escape) { handle() ? .handled : .ignored }
        } else {
            self
        }
    }
}

/// How long a composer tool takes to step aside for the text, or to come back.
public let tuckDuration: Double = 0.18

/// A composer tool that steps aside for the text: while `hidden` it fades out and slides `slide` towards the trailing
/// side while its width folds to `rest`, in `tuckDuration` with an ease-out, and comes back the same way. Under Reduce
/// Motion it changes at once. A hidden tool leaves the accessibility tree and takes no taps; the caller also turns its
/// button off.
public struct Tucked<Content: View>: View {
    let hidden: Bool
    let slide: CGFloat
    let rest: CGFloat
    let content: Content
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    /// The tool's own width, measured once it is drawn.
    @State private var natural: CGFloat?

    public init(hidden: Bool, slide: CGFloat = 16, rest: CGFloat = 0, @ViewBuilder content: () -> Content) {
        self.hidden = hidden
        self.slide = slide
        self.rest = rest
        self.content = content()
    }

    public var body: some View {
        content
            .fixedSize()
            .background(GeometryReader { proxy in
                Color.clear.preference(key: TuckedWidthKey.self, value: proxy.size.width)
            })
            .opacity(hidden ? 0 : 1)
            // Gone before it has moved far, so it never sits over the text that takes its place.
            .animation(reduceMotion ? nil : .easeOut(duration: tuckDuration * 0.6), value: hidden)
            .offset(x: hidden ? slide : 0)
            .frame(width: width, alignment: .leading)
            .onPreferenceChange(TuckedWidthKey.self) { natural = $0 }
            .animation(reduceMotion ? nil : .timingCurve(0, 0, 0.2, 1, duration: tuckDuration), value: hidden)
            .allowsHitTesting(!hidden)
            .accessibilityHidden(hidden)
    }

    private var width: CGFloat? {
        guard let natural else { return hidden ? rest : nil }
        return hidden ? min(rest, natural) : natural
    }
}

private struct TuckedWidthKey: PreferenceKey {
    static let defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = max(value, nextValue()) }
}

/// What the round button beside the composer does.
public enum SendButtonKind {
    case send, queue, retry, stop, done

    public var label: String {
        switch self {
        case .send: return "Send"
        case .queue: return "Queue message"
        case .retry: return "Retry"
        case .stop: return "Stop"
        case .done: return "Done"
        }
    }
}

/// Desktop's round send button as WhatsApp's circle beside the field, at the field's height. Empty, it is a quiet raised
/// circle lit like the field; once there is something to send it is the accent gradient lit like desktop's (a sheen from
/// the top, a light top edge, a dark bottom edge and a soft accent glow). Stop, while a turn runs and nothing is typed,
/// is the raised circle with the accent's square. Done, while dictating, is desktop's recorder Done: the text colour
/// with a check.
public struct SendButton: View {
    let kind: SendButtonKind
    let ready: Bool
    let busy: Bool
    let action: () -> Void

    public init(kind: SendButtonKind, ready: Bool, busy: Bool, action: @escaping () -> Void) {
        self.kind = kind
        self.ready = ready
        self.busy = busy
        self.action = action
    }

    public var body: some View {
        let filled = ready && kind != .stop && kind != .done
        Button(action: action) {
            ZStack {
                if filled {
                    Circle().fill(sendGradient)
                        .shadow(color: MousseColor.sendGlow, radius: 6, x: 0, y: 2)
                    Circle().fill(LinearGradient(stops: [
                        .init(color: MousseColor.sendSheen, location: 0), .init(color: MousseColor.sendSheenMid, location: 0.24),
                        .init(color: .clear, location: 0.52),
                    ], startPoint: .top, endPoint: .bottom))
                    // The inset light along the top and the shade along the bottom (--ui-specular-accent).
                    EdgeArc(from: 200, to: 340).stroke(MousseColor.sendEdgeTop, lineWidth: 1)
                    EdgeArc(from: 20, to: 160).stroke(MousseColor.sendEdgeBottom, lineWidth: 1)
                } else if kind == .done {
                    Circle().fill(busy ? MousseColor.text.opacity(0.12) : MousseColor.text)
                } else {
                    Color.clear.lit(Circle(), kind: .composer)
                }
                if busy {
                    Spinner(size: 16, color: filled ? MousseColor.onAccent : MousseColor.textSecondary)
                } else if kind == .stop {
                    // Desktop's square fills about a third of the circle.
                    IconView(icon: MousseIcons.stop, size: 38, color: ready ? MousseColor.accentText : MousseColor.textMuted)
                } else if kind == .done {
                    IconView(icon: MousseIcons.check, size: 20, color: MousseColor.raised, weight: 2.4)
                } else {
                    IconView(icon: kind == .retry ? MousseIcons.refresh : MousseIcons.send, size: 21,
                             color: filled ? MousseColor.onAccent : MousseColor.textMuted.opacity(ready ? 1 : 0.7),
                             weight: 2.2)
                }
            }
            .frame(width: MousseTokens.sendCircle, height: MousseTokens.sendCircle)
            .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .disabled(!ready || busy)
        .accessibilityLabel(kind.label)
    }
}

/// A 1pt arc just inside a circle, between two angles measured clockwise from the right.
private struct EdgeArc: Shape {
    let from: Double
    let to: Double

    func path(in rect: CGRect) -> Path {
        var path = Path()
        path.addArc(center: CGPoint(x: rect.midX, y: rect.midY), radius: (min(rect.width, rect.height) - 1) / 2,
                    startAngle: .degrees(from), endAngle: .degrees(to), clockwise: false)
        return path
    }
}

/// A picture or file waiting to go with a message: a picture's preview, or a file's icon, name and size, with a button
/// that takes it out.
public struct AttachmentChip: View {
    let name: String
    let removable: Bool
    let picture: UIImage?
    let file: Bool
    let detail: String?
    let remove: () -> Void

    public init(name: String, removable: Bool, picture: UIImage? = nil, file: Bool = false, detail: String? = nil,
                remove: @escaping () -> Void) {
        self.name = name
        self.removable = removable
        self.picture = picture
        self.file = file
        self.detail = detail
        self.remove = remove
    }

    public var body: some View {
        ZStack(alignment: .topTrailing) {
            Group {
                if file {
                    HStack(spacing: 8) {
                        IconView(icon: MousseIcons.file, size: 20, color: MousseColor.textSecondary)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(name).font(MousseType.subhead).foregroundStyle(MousseColor.text).lineLimit(1)
                                .truncationMode(.middle)
                            if let detail {
                                Text(detail).font(MousseType.caption).foregroundStyle(MousseColor.textSecondary).lineLimit(1)
                            }
                        }
                    }
                    .padding(.leading, 10).padding(.trailing, 14)
                    .frame(maxWidth: 220, minHeight: 58, maxHeight: 58, alignment: .leading)
                    .background(MousseColor.sunken)
                    .accessibilityElement(children: .combine)
                } else {
                    Group {
                        if let picture { Image(uiImage: picture).resizable().scaledToFill() } else { MousseColor.sunken }
                    }
                    .frame(width: 58, height: 58)
                    .accessibilityLabel(name)
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
            .padding(.top, 6).padding(.trailing, 6)
            if removable {
                Button(action: remove) {
                    IconView(icon: MousseIcons.close, size: 13, color: MousseColor.text, weight: 2.4)
                        .frame(width: 24, height: 24)
                        .background(MousseColor.elevated, in: Circle())
                        .overlay(Circle().stroke(MousseColor.lineStrong, lineWidth: 1))
                        .frame(width: 32, height: 32, alignment: .topTrailing)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Remove \(name)")
            }
        }
    }
}

/// The row of attachments along the composer's top, scrolling sideways when they don't fit.
public struct AttachmentRow<Content: View>: View {
    let content: Content

    public init(@ViewBuilder content: () -> Content) {
        self.content = content()
    }

    public var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) { content }
                .padding(.horizontal, 10).padding(.top, 10)
        }
    }
}

/// One way to attach something: its icon, its name, and a line under it (what it takes, or why it can't be used).
public struct AttachOption: Identifiable {
    public let id: String
    public let icon: MousseIcon
    public let title: String
    public let detail: String?
    public let enabled: Bool
    public let pick: () -> Void

    public init(icon: MousseIcon, title: String, detail: String? = nil, enabled: Bool = true, pick: @escaping () -> Void) {
        self.id = title
        self.icon = icon
        self.title = title
        self.detail = detail
        self.enabled = enabled
        self.pick = pick
    }
}

/// The paperclip's sheet rows: Photos, Camera, Files.
public struct AttachOptions: View {
    let options: [AttachOption]
    let picked: (AttachOption) -> Void

    public init(options: [AttachOption], picked: @escaping (AttachOption) -> Void) {
        self.options = options
        self.picked = picked
    }

    public var body: some View {
        VStack(spacing: 2) {
            ForEach(options) { option in
                Button { if option.enabled { picked(option) } } label: {
                    HStack(spacing: MousseTokens.space3) {
                        IconTile(icon: option.icon, color: option.enabled ? MousseColor.accentText : MousseColor.textMuted)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(option.title).font(MousseType.body)
                                .foregroundStyle(option.enabled ? MousseColor.text : MousseColor.textSecondary)
                            if let detail = option.detail {
                                Text(detail).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        }
                        Spacer(minLength: 0)
                    }
                    .padding(.horizontal, MousseTokens.space3).padding(.vertical, 8)
                    .frame(minHeight: 56)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                // Not `.disabled`: that dims the line saying why it can't be used. The row's own colours say so.
                .allowsHitTesting(option.enabled)
                .padding(.horizontal, MousseTokens.space2)
                .accessibilityElement(children: .combine)
            }
        }
    }
}

/// The paperclip's sheet: a title and its rows on the lit sheet surface, as tall as its rows. Picking one closes it.
public struct AttachSheet: View {
    let options: [AttachOption]
    let title: String
    let picked: (AttachOption) -> Void

    public init(options: [AttachOption], title: String = "Attach", picked: @escaping (AttachOption) -> Void) {
        self.options = options
        self.title = title
        self.picked = picked
    }

    public var body: some View {
        let sheet = VStack(alignment: .leading, spacing: MousseTokens.space3) {
            Text(title).font(MousseType.headline).foregroundStyle(MousseColor.text)
                .padding(.horizontal, MousseTokens.space5).padding(.top, MousseTokens.space5)
                .accessibilityAddTraits(.isHeader)
            AttachOptions(options: options, picked: picked)
            Spacer(minLength: 0)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .mousseSheetSurface()
        if #available(iOS 16, *) {
            sheet.presentationDetents([.height(CGFloat(options.count) * 66 + 84)]).presentationDragIndicator(.visible)
        } else {
            sheet
        }
    }
}
