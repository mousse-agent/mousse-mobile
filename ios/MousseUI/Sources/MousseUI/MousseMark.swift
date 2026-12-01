import SwiftUI

/// One stroked part of the outline logo (`MousseLogo`): its ops read from text (`MousseIcon.path`'s ops), and its
/// contours, one per move, which the draw-in traces side by side as desktop's dashes do.
public struct LogoPart {
    public let width: CGFloat
    public let path: Path
    let contours: [Path]

    public init(_ ops: String, width: CGFloat) {
        let numbers = ops.split(separator: " ").map { CGFloat(Double($0) ?? 0) }
        self.width = width
        path = MousseIcon.path(numbers)
        var starts: [Int] = []
        var i = 0
        while i < numbers.count {
            switch Int(numbers[i]) {
            case 0: starts.append(i); i += 3
            case 1: i += 3
            case 2: i += 7
            default: i += 1
            }
        }
        contours = starts.enumerated().map { index, start in
            let end = index + 1 < starts.count ? starts[index + 1] : numbers.count
            return MousseIcon.path(Array(numbers[start..<end]))
        }
    }
}

/// Desktop's draft length for a full glass (`FULL_GLASS_CHARS`).
public let fullGlassCharacters = 200

/// The animated Mousse mark of an empty thread, desktop's `EmptyThreadLogo` drawn natively on the 514-unit grid of its
/// outline logo: the outline traces itself in (440 ms a part, staggered as desktop's), then the swirl on top sways in
/// desktop's 9 s stop-motion loop, and a liquid rises in the glass as the draft grows (`fill`, 0 to 1: a full glass at
/// `fullGlassCharacters`), its surface rolling while there is any. One display-rate timeline drives it and only the
/// drawing reads the clock; like desktop's, it rests 30 s after the draft last changed. With motion held still (Reduce
/// Motion or Low Power Mode) it shows the drawn logo and the liquid's level without moving.
public struct AnimatedMousseMark: View {
    let fill: CGFloat
    let size: CGFloat
    @MotionStill private var still
    @Environment(\.colorScheme) private var scheme
    @State private var motion = MarkMotion()
    @State private var resting = false

    public init(fill: CGFloat, size: CGFloat = 72) {
        self.fill = min(1, max(0, fill))
        self.size = size
    }

    public var body: some View {
        // Desktop's soft glow reaches past the mark; the canvas is drawn larger and laid out at the mark's size.
        let reach = size * 0.62
        let canvas = reach * 2
        let still = self.still
        let fill = self.fill
        let motion = self.motion
        let dark = scheme == .dark
        TimelineView(.animation(minimumInterval: nil, paused: still || resting)) { timeline in
            let tick = timeline.date.timeIntervalSinceReferenceDate
            Canvas { context, area in
                // The clock's own time: a held timeline (resting) keeps its last date, and a draft change then must
                // ease from now.
                let now = max(tick, Date().timeIntervalSinceReferenceDate)
                if still { motion.settle(fill) } else { motion.step(now, fill: fill) }
                Self.draw(motion, dark: dark, in: &context, area: area, mark: size)
            }
        }
        .frame(width: canvas, height: canvas)
        .padding(-(reach - size / 2))
        .frame(width: size, height: size)
        .accessibilityElement()
        .accessibilityLabel("Mousse")
        .accessibilityAddTraits(.isImage)
        // Desktop's ambient rest: the pose holds once the draft has been still for 30 s.
        .task(id: (fill * 100).rounded()) {
            resting = false
            try? await Task.sleep(nanoseconds: 30_600_000_000)
            if !Task.isCancelled { resting = true }
        }
    }

    private static func draw(_ motion: MarkMotion, dark: Bool, in context: inout GraphicsContext, area: CGSize, mark: CGFloat) {
        let accent = MousseColor.accent
        let centre = CGPoint(x: area.width / 2, y: area.height / 2)
        let reach = mark * 0.62
        context.fill(
            Path(ellipseIn: CGRect(x: centre.x - reach, y: centre.y - reach, width: reach * 2, height: reach * 2)),
            with: .radialGradient(Gradient(colors: [accent.opacity(0.22), accent.opacity(0)]), center: centre,
                                  startRadius: 0, endRadius: reach))
        var logo = context
        let unit = mark / MousseLogo.grid
        logo.translateBy(x: centre.x - mark / 2, y: centre.y - mark / 2)
        logo.scaleBy(x: unit, y: unit)
        // The liquid, clipped to the inner bowl, under the outline.
        if motion.level > 0.001 {
            var liquid = logo
            liquid.clip(to: MousseLogo.inner.path)
            liquid.translateBy(x: -motion.waveShift, y: 178 + (1 - motion.level) * 196)
            liquid.fill(liquidBody, with: .color(accent.opacity(dark ? 0.3 : 0.24)))
            liquid.stroke(liquidSurface, with: .color(accent.opacity(0.75)), style: StrokeStyle(lineWidth: 5, lineCap: .round))
        }
        for (part, delay, duration, sways) in drawOrder {
            let traced = motion.traced(delay: delay, duration: duration)
            guard traced > 0 else { continue }
            if sways {
                var swirl = logo
                swirl.concatenate(motion.swirlTransform())
                drawPart(part, traced: traced, color: accent, in: swirl)
            } else {
                drawPart(part, traced: traced, color: accent, in: logo)
            }
        }
    }

    private static func drawPart(_ part: LogoPart, traced: CGFloat, color: Color, in context: GraphicsContext) {
        let stroke = StrokeStyle(lineWidth: part.width, lineCap: .round, lineJoin: .round)
        if traced >= 1 {
            context.stroke(part.path, with: .color(color), style: stroke)
            return
        }
        // Desktop's draw-in fades in over its first tenth.
        let alpha = min(1, max(0, traced / 0.1))
        for contour in part.contours {
            context.stroke(contour.trimmedPath(from: 0, to: traced), with: .color(color.opacity(alpha)), style: stroke)
        }
    }
}

/// The parts in desktop's file order, each with its draw-in delay and length in ms (`empty-logo.css`), and whether it is
/// the swirl that sways.
private let drawOrder: [(LogoPart, Double, Double, Bool)] = [
    (MousseLogo.stem, 110, 440, false),
    (MousseLogo.swirl, 160, 440, true),
    (MousseLogo.glass, 0, 440, false),
    (MousseLogo.inner, 70, 440, false),
    (MousseLogo.rim, 0, 440, false),
    (MousseLogo.eyeLeft, 400, 200, false),
    (MousseLogo.eyeRight, 400, 200, false),
]

/// The liquid's rolling surface, desktop's `M-128 0` and fifteen `q16 -7 32 0 t32 0`.
private let liquidSurface: Path = {
    var path = Path()
    path.move(to: CGPoint(x: -128, y: 0))
    var x: CGFloat = -128
    for index in 0..<30 {
        path.addQuadCurve(to: CGPoint(x: x + 32, y: 0), control: CGPoint(x: x + 16, y: index % 2 == 0 ? -7 : 7))
        x += 32
    }
    return path
}()

private let liquidBody: Path = {
    var path = liquidSurface
    path.addLine(to: CGPoint(x: 832, y: 420))
    path.addLine(to: CGPoint(x: -128, y: 420))
    path.closeSubpath()
    return path
}()

/// The mark's clock: the draw-in, the swirl's loop, the liquid following the draft, and its surface rolling. Plain
/// fields, not state; the timeline is what makes it draw again.
final class MarkMotion {
    private var start: TimeInterval?
    private var now: TimeInterval = 0
    private var lastFill: CGFloat = -1
    private var levelFrom: CGFloat = 0
    private var levelTo: CGFloat = 0
    private var levelSince: TimeInterval = 0
    private var settled = false

    private(set) var level: CGFloat = 0
    private(set) var waveShift: CGFloat = 0

    /// Held still: the drawn logo and the draft's level.
    func settle(_ fill: CGFloat) {
        settled = true
        level = fill
        waveShift = 0
    }

    func step(_ time: TimeInterval, fill: CGFloat) {
        settled = false
        if start == nil {
            start = time
            levelSince = time
        }
        now = time
        let wanted = (fill * 100).rounded(.down) / 100
        if wanted != lastFill {
            levelFrom = level
            levelTo = wanted
            levelSince = time
            lastFill = wanted
        }
        // Desktop's 520 ms cubic-bezier(0.3, 0.7, 0.25, 1) for the level.
        let t = min(1, max(0, CGFloat((time - levelSince) / 0.52)))
        level = levelFrom + (levelTo - levelFrom) * cubicBezier(t, 0.3, 0.7, 0.25, 1)
        // The surface moves 64 units every 2.6 s in 32 steps.
        let wave = CGFloat((time - (start ?? time)).truncatingRemainder(dividingBy: 2.6) / 2.6)
        waveShift = levelTo > 0 ? (wave * 32).rounded(.down) / 32 * 64 : 0
    }

    /// How far a part has traced itself in, 0 to 1.
    func traced(delay: Double, duration: Double) -> CGFloat {
        if settled { return 1 }
        let ms = (now - (start ?? now)) * 1000 - delay
        return cubicBezier(min(1, max(0, CGFloat(ms / duration))), 0.45, 0, 0.2, 1)
    }

    /// The swirl's pose in its 9 s loop, about desktop's transform origin (49.8%, 29.57% of the grid): CSS's
    /// `rotate() skewX() scale()`, so the scale applies first, then the skew, then the rotation.
    func swirlTransform() -> CGAffineTransform {
        guard !settled, let start else { return .identity }
        let drawnAt = start + 0.65
        guard now >= drawnAt else { return .identity }
        let p = CGFloat((now - drawnAt).truncatingRemainder(dividingBy: 9) / 9)
        let pose = wobblePose(p)
        let ox = 0.498 * MousseLogo.grid
        let oy = 0.2957 * MousseLogo.grid
        return CGAffineTransform(translationX: -ox, y: -oy)
            .concatenating(CGAffineTransform(scaleX: pose.scaleX, y: pose.scaleY))
            .concatenating(CGAffineTransform(a: 1, b: 0, c: tan(pose.skew * .pi / 180), d: 1, tx: 0, ty: 0))
            .concatenating(CGAffineTransform(rotationAngle: pose.rotate * .pi / 180))
            .concatenating(CGAffineTransform(translationX: ox, y: oy))
    }
}

/// Desktop's `empty-logo-wobble` keyframes: (at, rotate°, skewX°, scaleX, scaleY, stepped to the next).
private let wobbleFrames: [[CGFloat]] = [
    [0, 0, 0, 1, 1, 0],
    [0.20, -9, 4, 1, 1, 1],
    [0.26, -5.5, 1.5, 1.015, 0.985, 1],
    [0.31, -7.5, 3, 1, 1, 0],
    [0.50, 0, 0, 0.97, 1.05, 1],
    [0.55, 0, 0, 1.025, 0.975, 1],
    [0.59, 0, 0, 0.99, 1.02, 0],
    [0.70, 9, -4, 1, 1, 1],
    [0.76, 5.5, -1.5, 1.015, 0.985, 1],
    [0.81, 7.5, -3, 1, 1, 0],
    [1, 0, 0, 1, 1, 0],
]

/// Desktop's `--empty-logo-wobble-ease`: a sine ease in and out held in 24 steps.
private let wobbleSteps: [CGFloat] = [
    0.0008, 0.0076, 0.0214, 0.0427, 0.0715, 0.108, 0.1522, 0.2035, 0.2616, 0.3253, 0.3933, 0.4641,
    0.5359, 0.6067, 0.6747, 0.7384, 0.7965, 0.8478, 0.892, 0.9285, 0.9573, 0.9786, 0.9924, 0.9992,
]

private func wobblePose(_ p: CGFloat) -> (rotate: CGFloat, skew: CGFloat, scaleX: CGFloat, scaleY: CGFloat) {
    let found = wobbleFrames.firstIndex { $0[0] > p } ?? 0
    let next = found <= 0 ? wobbleFrames.count - 1 : found
    let a = wobbleFrames[next - 1]
    let b = wobbleFrames[next]
    let local = min(1, max(0, (p - a[0]) / (b[0] - a[0])))
    let eased = a[5] == 1 ? (local * 6).rounded(.down) / 6 : wobbleSteps[min(Int(local * 24), 23)]
    func at(_ i: Int) -> CGFloat { a[i] + (b[i] - a[i]) * eased }
    return (at(1), at(2), at(3), at(4))
}

/// CSS's cubic-bezier(x1, y1, x2, y2) at time `t`, solved for x by bisection.
func cubicBezier(_ t: CGFloat, _ x1: CGFloat, _ y1: CGFloat, _ x2: CGFloat, _ y2: CGFloat) -> CGFloat {
    if t <= 0 { return 0 }
    if t >= 1 { return 1 }
    func curve(_ s: CGFloat, _ p1: CGFloat, _ p2: CGFloat) -> CGFloat {
        3 * (1 - s) * (1 - s) * s * p1 + 3 * (1 - s) * s * s * p2 + s * s * s
    }
    var lo: CGFloat = 0
    var hi: CGFloat = 1
    var s = t
    for _ in 0..<20 {
        s = (lo + hi) / 2
        if curve(s, x1, x2) < t { lo = s } else { hi = s }
    }
    return curve(s, y1, y2)
}
