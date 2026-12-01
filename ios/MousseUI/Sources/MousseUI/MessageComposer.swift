import SwiftUI

/// Desktop's composer on a phone: one raised, rounded field that grows with the text, holding the caller's controls.
/// `top` sits above the text (attachments waiting to go, a quoted reply), `leading` before it (attach), `trailing` after
/// it (emoji, the microphone, a steer pill), then `action` (send or stop), and `bottom` under it all (the thread's model,
/// effort and access). Focusing it runs desktop's rim glint once.
public struct MessageComposer<Top: View, Leading: View, Trailing: View, Action: View, Bottom: View>: View {
    @Binding var text: String
    let focused: FocusState<Bool>.Binding
    let enabled: Bool
    let placeholder: String
    let top: Top
    let leading: Leading
    let trailing: Trailing
    let action: Action
    let bottom: Bottom
    /// Focusing it runs the rim glint once from 30% to the middle, then it rests there.
    @State private var glintAt: CGFloat = 0.5
    @MotionStill private var still

    public init(text: Binding<String>, focused: FocusState<Bool>.Binding, enabled: Bool = true,
                placeholder: String = "Message",
                @ViewBuilder top: () -> Top, @ViewBuilder leading: () -> Leading,
                @ViewBuilder trailing: () -> Trailing, @ViewBuilder action: () -> Action,
                @ViewBuilder bottom: () -> Bottom) {
        _text = text
        self.focused = focused
        self.enabled = enabled
        self.placeholder = placeholder
        self.top = top()
        self.leading = leading()
        self.trailing = trailing()
        self.action = action()
        self.bottom = bottom()
    }

    public var body: some View {
        VStack(spacing: 0) {
            top
            HStack(alignment: .bottom, spacing: 0) {
                leading
                field
                trailing
                action
            }
            .padding(4)
            bottom
        }
        .lit(RoundedRectangle(cornerRadius: MousseTokens.radiusComposer, style: .continuous), kind: .composer, glintAt: glintAt)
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
        Group {
            if #available(iOS 16, *) {
                TextField(placeholder, text: $text, axis: .vertical).lineLimit(1...6)
            } else {
                TextField(placeholder, text: $text)
            }
        }
        .focused(focused)
        .font(MousseType.body)
        .foregroundStyle(MousseColor.text)
        .tint(MousseColor.accent)
        .padding(.vertical, 12)
        .frame(minHeight: 44)
        .disabled(!enabled)
        .accessibilityLabel(placeholder)
    }
}

/// What the round button at the composer's end does.
public enum SendButtonKind {
    case send, queue, retry, stop

    public var label: String {
        switch self {
        case .send: return "Send"
        case .queue: return "Queue message"
        case .retry: return "Retry"
        case .stop: return "Stop"
        }
    }
}

/// Desktop's round send button. Empty, it is a quiet neutral circle; once there is something to send it is the accent
/// gradient lit like desktop's (a sheen from the top, a light top edge, a dark bottom edge and a soft accent glow). Stop,
/// while a turn runs and nothing is typed, is a neutral circle with the accent's square.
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
        let filled = ready && kind != .stop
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
                } else {
                    Circle().fill(MousseColor.pressed)
                }
                if busy {
                    Spinner(size: 16, color: filled ? MousseColor.onAccent : MousseColor.textSecondary)
                } else if kind == .stop {
                    // Desktop's square fills about a third of the circle.
                    IconView(icon: MousseIcons.stop, size: 30, color: ready ? MousseColor.accentText : MousseColor.textMuted)
                } else {
                    IconView(icon: kind == .retry ? MousseIcons.refresh : MousseIcons.send, size: 19,
                             color: filled ? MousseColor.onAccent : MousseColor.textMuted.opacity(ready ? 1 : 0.7),
                             weight: 2.2)
                }
            }
            .frame(width: MousseTokens.sendButton, height: MousseTokens.sendButton)
            .frame(width: 44, height: 44)
            .contentShape(Rectangle())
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
