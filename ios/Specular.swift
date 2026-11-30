import Combine
import SwiftUI
import UIKit

/// Whether Low Power Mode is on, kept current from the system's power notifications.
final class PowerState: ObservableObject {
    static let shared = PowerState()
    @Published private(set) var lowPower = ProcessInfo.processInfo.isLowPowerModeEnabled
    private var observer: NSObjectProtocol?

    private init() {
        observer = NotificationCenter.default.addObserver(forName: .NSProcessInfoPowerStateDidChange, object: nil, queue: .main) { [weak self] _ in
            self?.lowPower = ProcessInfo.processInfo.isLowPowerModeEnabled
        }
    }
}

/// Whether decorative motion holds still: faces, sheens, shimmers and drifting bands. True when Reduce Motion or Low
/// Power Mode is on. Progress (spinners, working dots) keeps moving in Low Power Mode and follows Reduce Motion only.
@propertyWrapper
struct MotionStill: DynamicProperty {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ObservedObject private var power = PowerState.shared

    init() {}

    var wrappedValue: Bool { reduceMotion || power.lowPower }
}

/// Desktop's lit surfaces (polish.css "Specular lighting" and specular.css), as Specular.kt draws them:
/// - the specular ring: a 1pt edge brightest along the top, faint halfway down and gone at the bottom, in place of a border;
/// - a radial sheen falling from the top (125% × 78% at 50% −8%);
/// - a hairline glint along the top edge, 46% wide, fading out before the corners;
/// - on light, no glint or sheen: a white surface with a hairline and desktop's soft shadow.
/// Everything is drawn in one pass behind the content, so it costs no extra layers while a list scrolls.
enum LitKind { case card, composer, sheet, pill }

struct LitSurface<S: Shape>: View, Animatable {
    let shape: S
    var fill: Color = MousseColor.raised
    var kind: LitKind = .card
    /// Where the glint's middle sits along the top edge, as a fraction of the width.
    var glintAt: CGFloat = 0.5
    @Environment(\.colorScheme) private var scheme

    var animatableData: CGFloat {
        get { glintAt }
        set { glintAt = newValue }
    }

    var body: some View {
        let dark = scheme == .dark
        ZStack {
            if !dark && kind != .sheet {
                // The soft shadow under a light surface; drawn by the fill alone so the content isn't shadowed.
                shape.fill(fill)
                    .shadow(color: MousseColor.shadow, radius: kind == .card ? 3 : 8, x: 0, y: kind == .card ? 1 : 3)
            }
            Canvas { context, size in
                let rect = CGRect(origin: .zero, size: size)
                let path = shape.path(in: rect)
                context.clip(to: path)
                context.fill(path, with: .color(fill))
                if dark {
                    let composer = kind == .composer
                    let sheenTop = composer ? MousseColor.sheenComposerTop : MousseColor.sheenTop
                    let sheenMid = composer ? MousseColor.sheenComposerMid : MousseColor.sheenMid
                    // The sheen is an ellipse 125% of the width across and 78% of the height down, centred 8% above the top.
                    let rx = size.width * 1.25
                    let ry = size.height * 0.78
                    let centre = CGPoint(x: size.width / 2, y: -size.height * 0.08)
                    var sheen = context
                    sheen.translateBy(x: centre.x, y: centre.y)
                    sheen.scaleBy(x: 1, y: ry / rx)
                    sheen.fill(
                        Path(ellipseIn: CGRect(x: -rx, y: -rx, width: rx * 2, height: rx * 2)),
                        with: .radialGradient(
                            Gradient(stops: [
                                .init(color: sheenTop, location: 0), .init(color: sheenMid, location: 0.34),
                                .init(color: .clear, location: 0.64),
                            ]),
                            center: .zero, startRadius: 0, endRadius: rx
                        )
                    )
                    if kind != .sheet {
                        let glint = composer ? MousseColor.glintComposer : MousseColor.glint
                        let width = size.width * 0.46
                        let left = size.width * glintAt - width / 2
                        context.fill(
                            Path(CGRect(x: left, y: 0, width: width, height: 1)),
                            with: .linearGradient(Gradient(colors: [.clear, glint, .clear]),
                                                  startPoint: CGPoint(x: left, y: 0), endPoint: CGPoint(x: left + width, y: 0))
                        )
                    }
                    // A 2pt stroke centred on the outline, clipped to the inside: a 1pt ring.
                    context.stroke(path, with: .linearGradient(
                        Gradient(stops: [
                            .init(color: MousseColor.specularTop, location: 0), .init(color: MousseColor.specularMid, location: 0.55),
                            .init(color: .clear, location: 1),
                        ]),
                        startPoint: .zero, endPoint: CGPoint(x: 0, y: size.height)
                    ), lineWidth: 2)
                } else {
                    context.stroke(path, with: .color(MousseColor.line), lineWidth: 2)
                }
            }
        }
        .accessibilityHidden(true)
    }
}

extension View {
    /// A lit surface behind the view: see [LitSurface].
    func lit<S: Shape>(_ shape: S, fill: Color = MousseColor.raised, kind: LitKind = .card, glintAt: CGFloat = 0.5) -> some View {
        background(LitSurface(shape: shape, fill: fill, kind: kind, glintAt: glintAt))
    }

    /// The usual raised card: lit on the card shape.
    func litCard(padding: CGFloat = MousseTokens.space4) -> some View {
        self.padding(padding).lit(RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous))
    }

    /// specular.css's selected row behind the view.
    func selectedBand<S: Shape>(_ shape: S, _ selected: Bool = true) -> some View {
        background(Group { if selected { SelectedBand(shape: shape) } })
    }
}

/// One lit surface for a group of rows, with hairlines between them (never nested).
struct GroupCard<Content: View>: View {
    @ViewBuilder let content: () -> Content

    var body: some View {
        VStack(spacing: 0, content: content)
            .frame(maxWidth: .infinity)
            .clipShape(RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous))
            .lit(RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous))
    }
}

/// specular.css's selected row: a soft horizontal band of light (a shade on light) and a 1pt edge with the same band,
/// fading towards the bottom. The band's middle drifts slowly left and right over five seconds, a few steps a second; it
/// holds still when motion is held.
struct SelectedBand<S: Shape>: View {
    let shape: S
    @MotionStill private var still

    var body: some View {
        if still {
            BandCanvas(shape: shape, drift: 0.5)
        } else {
            TimelineView(.periodic(from: Date(timeIntervalSinceReferenceDate: 0), by: 5.0 / 75)) { timeline in
                BandCanvas(shape: shape, drift: Self.drift(at: timeline.date.timeIntervalSinceReferenceDate))
            }
        }
    }

    /// 0.3 → 0.7 over five seconds and back, in 75 steps each way.
    static func drift(at seconds: TimeInterval) -> CGFloat {
        let phase = seconds.truncatingRemainder(dividingBy: 10)
        let u = phase < 5 ? phase / 5 : (10 - phase) / 5
        return 0.3 + 0.4 * CGFloat((u * 75).rounded(.down) / 75)
    }
}

private struct BandCanvas<S: Shape>: View {
    let shape: S
    let drift: CGFloat

    var body: some View {
        Canvas { context, size in
            let path = shape.path(in: CGRect(origin: .zero, size: size))
            // The band is twice the row's width; at position p its middle sits at (1 − p) of the row.
            let middle = size.width * (1 - drift)
            func band(_ edge: Color, _ mid: Color) -> GraphicsContext.Shading {
                .linearGradient(
                    Gradient(stops: [
                        .init(color: edge, location: 0), .init(color: edge, location: 0.25), .init(color: mid, location: 0.5),
                        .init(color: edge, location: 0.75), .init(color: edge, location: 1),
                    ]),
                    startPoint: CGPoint(x: middle - size.width, y: 0), endPoint: CGPoint(x: middle + size.width, y: 0)
                )
            }
            context.clip(to: path)
            context.fill(Path(CGRect(origin: .zero, size: size)), with: band(MousseColor.bandEdge, MousseColor.bandMid))
            // The edge: the band's light along the top, gone by the bottom.
            context.stroke(path, with: band(MousseColor.bandRingEdge, MousseColor.bandRingMid), lineWidth: 2)
            context.fill(
                Path(CGRect(x: 0, y: size.height - 1, width: size.width, height: 1)),
                with: .linearGradient(
                    Gradient(stops: [.init(color: .clear, location: 0.45), .init(color: MousseColor.canvas.opacity(0.75), location: 1)]),
                    startPoint: .zero, endPoint: CGPoint(x: 0, y: size.height)
                )
            )
        }
        .accessibilityHidden(true)
    }
}

/// Desktop's working shimmer: the words in their colour with a soft light passing across them every 1.2 s. Plain when
/// motion is held. The light is part of the text's own fill, so it needs no extra layer.
struct ShimmerText: View {
    let text: String
    var font: Font = MousseType.callout
    var color: Color = MousseColor.textSecondary
    @MotionStill private var still
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        if still {
            label.foregroundStyle(color)
        } else {
            TimelineView(.animation(minimumInterval: 1.0 / 30)) { timeline in
                let phase = CGFloat(timeline.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1.2) / 1.2)
                label.foregroundStyle(fill(phase))
            }
        }
    }

    private var label: some View {
        Text(text).font(font).lineLimit(1).truncationMode(.tail)
    }

    /// The text colour with the light drawn over it at 85%, across a band 45% of the width.
    private func fill(_ phase: CGFloat) -> LinearGradient {
        let traits = UITraitCollection(userInterfaceStyle: scheme == .dark ? .dark : .light)
        let base = UIColor(color).resolvedColor(with: traits)
        let light = scheme == .dark ? UIColor.white : UIColor(MousseColor.text).resolvedColor(with: traits)
        let band: CGFloat = 0.45
        let left = -band + (1 + band * 2) * phase - band / 2
        return LinearGradient(
            stops: [.init(color: color, location: 0), .init(color: Color(over(base, light, 0.85)), location: 0.5), .init(color: color, location: 1)],
            startPoint: UnitPoint(x: left, y: 0.5), endPoint: UnitPoint(x: left + band, y: 0.5)
        )
    }

    private func over(_ base: UIColor, _ top: UIColor, _ alpha: CGFloat) -> UIColor {
        var (r1, g1, b1, a1): (CGFloat, CGFloat, CGFloat, CGFloat) = (0, 0, 0, 0)
        var (r2, g2, b2, a2): (CGFloat, CGFloat, CGFloat, CGFloat) = (0, 0, 0, 0)
        base.getRed(&r1, green: &g1, blue: &b1, alpha: &a1)
        top.getRed(&r2, green: &g2, blue: &b2, alpha: &a2)
        let t = alpha * a2
        // Drawn atop the text, the light keeps the text's own coverage.
        return UIColor(red: r1 + (r2 - r1) * t, green: g1 + (g2 - g1) * t, blue: b1 + (b2 - b1) * t, alpha: a1)
    }
}

extension View {
    /// A sheet's page on desktop's lit elevated surface: the sheen and edge from the top, rows straight on it.
    func mousseSheetSurface() -> some View {
        modifier(MousseSheetSurface())
    }
}

private struct MousseSheetSurface: ViewModifier {
    func body(content: Content) -> some View {
        let surface = LitSurface(shape: Rectangle(), fill: MousseColor.elevated, kind: .sheet).ignoresSafeArea()
        if #available(iOS 16, *) {
            content.background(surface)
                .toolbarBackground(MousseColor.elevated, for: .navigationBar)
                .scrollDismissesKeyboard(.interactively)
        } else {
            content.background(surface)
        }
    }
}

/// One choice in a sheet: its name, an optional line under it, and a check when it is the current one, which sits in
/// specular.css's band of light.
struct ChoiceRow: View {
    let title: String
    var detail: String? = nil
    var selected = false
    var icon: MousseIcon? = nil
    let action: () -> Void
    @Environment(\.isEnabled) private var enabled

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous)
        Button(action: action) {
            HStack(spacing: 0) {
                if let icon {
                    IconView(icon: icon, size: 19, color: MousseColor.textSecondary).padding(.trailing, MousseTokens.space3)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(MousseType.body).foregroundStyle(MousseColor.text).lineLimit(2)
                    if let detail { Text(detail).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary) }
                }
                Spacer(minLength: 0)
                if selected {
                    IconView(icon: MousseIcons.check, size: 18, color: MousseColor.accentText).padding(.leading, MousseTokens.space2)
                }
            }
            .padding(.horizontal, MousseTokens.space3).padding(.vertical, 10)
            .frame(minHeight: MousseTokens.touch)
            .selectedBand(shape, selected)
            .contentShape(shape)
            .opacity(enabled ? 1 : 0.45)
        }
        .buttonStyle(.plain)
        .padding(.horizontal, MousseTokens.space2)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
