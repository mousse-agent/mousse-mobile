import SwiftUI

/// An icon on a 24-unit grid, from the one catalogue: a line icon from design/mobile-icons.json (`MousseIcons`) or a
/// provider's logo from design/provider-icons (`MousseMarks`). Ops are those of scripts/generate-mobile-tokens.py.
public struct MousseIcon {
    public let name: String
    public var stroke: [CGFloat] = []
    public var fill: [CGFloat] = []
    public var circles: [CGFloat] = []
    public var fillCircles: [CGFloat] = []
    public var rects: [CGFloat] = []
    public var fillRects: [CGFloat] = []
    /// A logo's filled shapes, painted in order.
    public var layers: [MarkLayer] = []

    public init(name: String, stroke: [CGFloat] = [], fill: [CGFloat] = [], circles: [CGFloat] = [],
                fillCircles: [CGFloat] = [], rects: [CGFloat] = [], fillRects: [CGFloat] = [], layers: [MarkLayer] = []) {
        self.name = name
        self.stroke = stroke
        self.fill = fill
        self.circles = circles
        self.fillCircles = fillCircles
        self.rects = rects
        self.fillRects = fillRects
        self.layers = layers
    }

    /// A provider's logo rather than a line icon.
    public var isMark: Bool { !layers.isEmpty }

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

/// How a logo's shape is filled. Gradients are in grid units: the generator folds a logo's gradient transforms into
/// their end points, as on Android.
public enum MarkPaint {
    /// In the icon's colour (the logo's `currentColor`), at this opacity.
    case tint(CGFloat)
    case solid(UInt32)
    /// From (x1, y1) to (x2, y2).
    case linear([CGFloat], offsets: [CGFloat], colors: [UInt32])
    /// Round, at (cx, cy) with a radius.
    case radial([CGFloat], offsets: [CGFloat], colors: [UInt32])
}

/// One filled shape of a logo; its ops are read from text when the logo is first used.
public struct MarkLayer {
    public let ops: [CGFloat]
    public let path: Path
    public let evenOdd: Bool
    public let paint: MarkPaint

    public init(_ ops: String, evenOdd: Bool, paint: MarkPaint) {
        self.ops = ops.split(separator: " ").map { CGFloat(Double($0) ?? 0) }
        self.path = MousseIcon.path(self.ops)
        self.evenOdd = evenOdd
        self.paint = paint
    }
}

private func markColor(_ argb: UInt32) -> Color {
    Color(.sRGB, red: Double((argb >> 16) & 0xFF) / 255, green: Double((argb >> 8) & 0xFF) / 255,
          blue: Double(argb & 0xFF) / 255, opacity: Double(argb >> 24) / 255)
}

private func markGradient(_ offsets: [CGFloat], _ colors: [UInt32]) -> Gradient {
    Gradient(stops: zip(offsets, colors).map { Gradient.Stop(color: markColor($0.1), location: $0.0) })
}

/// Draws any icon of the catalogue. A line icon is drawn in `color`; a logo keeps its own colours, and its one-ink
/// parts (and one-ink logos such as OpenAI's) follow `color`, so they read on light and dark.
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
            for layer in icon.layers { draw(layer, in: context) }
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

    private func draw(_ layer: MarkLayer, in context: GraphicsContext) {
        let style = FillStyle(eoFill: layer.evenOdd)
        switch layer.paint {
        case .tint(let alpha):
            context.fill(layer.path, with: .color(color.opacity(alpha)), style: style)
        case .solid(let argb):
            context.fill(layer.path, with: .color(markColor(argb)), style: style)
        case let .linear(p, offsets, colors):
            context.fill(layer.path, with: .linearGradient(markGradient(offsets, colors), startPoint: CGPoint(x: p[0], y: p[1]),
                                                          endPoint: CGPoint(x: p[2], y: p[3])), style: style)
        case let .radial(c, offsets, colors):
            context.fill(layer.path, with: .radialGradient(markGradient(offsets, colors), center: CGPoint(x: c[0], y: c[1]),
                                                          startRadius: 0, endRadius: c[2]), style: style)
        }
    }
}

/// The mark for a provider instance or llmProvider id; a thread with no provider shows its model's maker. Anything
/// without a logo shows the generic mark, as on desktop.
public func providerIcon(_ provider: String?, model: String? = nil) -> MousseIcon {
    MousseIconKeys.markKey(provider: provider, model: model).flatMap { MousseMarks.byKey[$0] } ?? MousseIcons.provider
}

/// A file's icon by its extension (design/mobile-icon-map.json); a folder is a folder.
public func fileIcon(_ name: String, directory: Bool = false) -> MousseIcon {
    directory ? MousseIcons.folder : MousseIcons.byName[MousseIconKeys.fileIconName(name)] ?? MousseIcons.file
}

/// An effort level as bars: low one, medium two, high three, anything above four; the model's default a gauge.
public func effortIcon(_ effort: String?) -> MousseIcon {
    MousseIcons.byName[MousseIconKeys.effortIconName(effort)] ?? MousseIcons.gauge
}

/// Desktop's access mode icons; an unknown mode shows Ask's, as on desktop.
public func accessIcon(_ mode: String?) -> MousseIcon {
    MousseIcons.byName[MousseIconKeys.accessIconName(mode)] ?? MousseIcons.accessAsk
}

/// How the phone reaches a computer (`MobileReach.kind`): the same network, a tunnel or a relay.
public func reachIcon(_ kind: String) -> MousseIcon {
    MousseIcons.byName[MousseIconKeys.reachIconName(kind)] ?? MousseIcons.link
}
