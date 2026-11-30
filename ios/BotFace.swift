import ImageIO
import SwiftUI
import UIKit

/// How much a face moves: all of desktop's motion, only its blinks (faces beside messages), or none.
enum FaceMotion { case live, blink, still }

/// A bot's face, drawn the way desktop's hybrid face draws it: the clay body baked per state (Mousse Client's layers, from
/// the desktop shader) with the eyes moving on top: blinks, glances, breathing, a sway, and each state's own move. A face
/// picture the desktop drew of the look is replaced by this live drawing, as desktop never shows its own still; any other
/// `face.png` wins and moves as a whole. When the layers can't be read it draws desktop's flat face. Motion holds still
/// when Reduce Motion or Low Power Mode is on, and stops off screen.
struct BotFace: View {
    let row: MobileBotRow
    let picture: UIImage?
    var size: CGFloat = MousseTokens.faceList
    var label: String? = nil
    var motion: FaceMotion = .live
    var happy = false
    @MotionStill private var held
    @State private var animator: FaceAnimator
    @State private var start = Date()
    /// A face that only blinks wakes its clock for each blink.
    @State private var blinking = false

    init(row: MobileBotRow, picture: UIImage?, size: CGFloat = MousseTokens.faceList, label: String? = nil,
         motion: FaceMotion = .live, happy: Bool = false) {
        self.row = row
        self.picture = picture
        self.size = size
        self.label = label
        self.motion = motion
        self.happy = happy
        _animator = State(initialValue: FaceAnimator(seed: javaHash(row.id)))
    }

    static func key(owner: String, row: MobileBotRow) -> String {
        ["botFace", owner, row.id, row.appearance].map { "\($0.utf8.count):\($0)" }.joined()
    }

    /// Reads the bot's saved face picture once per look, keeping it in the bounded picture cache. The desktop's own
    /// drawing of the look isn't fetched: the phone draws the look live.
    static func load(owner: String, row: MobileBotRow, watcher: MobileBots?) async -> UIImage? {
        let key = key(owner: owner, row: row)
        if let cached = threadPictures.object(forKey: key as NSString) { return cached }
        guard !row.faceDrawn, let bytes = await watcher?.face(bot: row.id), !Task.isCancelled else { return nil }
        return cachePicture(bytes, key: key)
    }

    var body: some View {
        let face = FaceLayers.load(row.faceLayers, happy: happy)
        let drawn = face.layers != nil
        let state = face.names.first?.split(separator: "-").dropFirst().first.map(String.init) ?? "idle"
        let custom = (!row.faceDrawn || !drawn) ? picture : nil
        // The look is read only for the flat face, drawn when there is neither a picture nor layers.
        let look = custom == nil && !drawn ? FaceLook(appearance: row.appearance, state: state) : nil
        let mode: FaceMotion = held ? .still : motion
        let scene = FaceScene(layers: face.layers, custom: custom, look: look, state: state, animator: animator, start: start)
        Group {
            switch mode {
            case .still:
                scene.canvas(at: start, motion: .still)
            case .live, .blink:
                TimelineView(.animation(minimumInterval: 1.0 / 60, paused: mode == .blink && !blinking)) { timeline in
                    scene.canvas(at: timeline.date, motion: mode)
                }
            }
        }
        .frame(width: size * (1 + 2 * faceOverflow), height: size * (1 + 2 * faceOverflow))
        .frame(width: size, height: size)
        .allowsHitTesting(false)
        .task(id: mode == .blink) {
            guard mode == .blink else { return }
            while !Task.isCancelled {
                let wait = animator.nextChange(Float(Date().timeIntervalSince(start)))
                if wait > 0.05 {
                    blinking = false
                    try? await Task.sleep(nanoseconds: UInt64((Double(wait) - 0.03) * 1e9))
                    continue
                }
                blinking = true
                // Frames run until the blink is over and the next one is set.
                try? await Task.sleep(nanoseconds: 16_000_000)
            }
        }
        .accessibilityElement()
        .accessibilityLabel(label ?? "")
        .accessibilityHidden(label == nil)
    }
}

/// One frame of a face: its pose, and the layers, picture or flat face drawn in it.
private struct FaceScene {
    let layers: [FaceLayer]?
    let custom: UIImage?
    let look: FaceLook?
    let state: String
    let animator: FaceAnimator
    let start: Date

    func canvas(at date: Date, motion: FaceMotion) -> some View {
        let t = Float(date.timeIntervalSince(start))
        animator.set(state, t)
        let pose = animator.pose(t, motion)
        // The canvas reaches a fifth of the face past each side, so a hop, a lean or the sleep mark isn't cut off at the
        // face's frame (Compose doesn't clip a face either).
        return Canvas { canvas, outer in
            var context = canvas
            let size = CGSize(width: outer.width / (1 + 2 * faceOverflow), height: outer.height / (1 + 2 * faceOverflow))
            context.translateBy(x: size.width * faceOverflow, y: size.height * faceOverflow)
            var posed = context
            posed.pose(pose, size)
            if let custom {
                posed.draw(posed.resolve(Image(uiImage: custom).interpolation(.high)), in: CGRect(origin: .zero, size: size))
            } else if let layers {
                // The baked layers end in a flat cut at the frame's bottom; keep that cut level when the face hops or leans.
                var level = context
                level.clip(to: Path(CGRect(x: -size.width, y: -size.height,
                                           width: size.width * 3, height: size.height * 2 - bottomLift(pose, size))))
                level.pose(pose, size)
                for layer in layers { level.drawLayer(layer, pose, size) }
            } else if let look {
                FlatFace.draw(look, open: CGFloat(pose.open), in: posed, size: size)
            }
            if state == "paused" { context.drawSleepMark(CGFloat(pose.z), size) }
        }
    }
}

/// How far a face may draw past its frame on each side, as a fraction of its size.
private let faceOverflow: CGFloat = 0.2

/// How far a posed face's bottom edge rises at its highest point: the hop, the lean of its corners and a crouch.
func bottomLift(_ pose: FacePose, _ size: CGSize) -> CGFloat {
    max(0, CGFloat(pose.hop)) * size.height + abs(sin(CGFloat(pose.roll))) * size.width / 2
        + max(0, 1 - CGFloat(pose.squash)) * size.height * 0.08
}

/// Loads a bot's saved face picture through the bots watch, then draws the face.
struct LoadedBotFace: View {
    let owner: String
    let row: MobileBotRow
    let watcher: MobileBots?
    var size: CGFloat = MousseTokens.faceList
    var motion: FaceMotion = .live
    var happy = false
    @State private var picture: UIImage?

    var body: some View {
        BotFace(row: row, picture: picture, size: size, motion: motion, happy: happy)
            .task(id: watcher == nil ? nil : BotFace.key(owner: owner, row: row) + (row.faceDrawn ? "/drawn" : "")) {
                picture = await BotFace.load(owner: owner, row: row, watcher: watcher)
            }
    }
}

/// The layers for the face, with desktop's happy pose (an idle face for a moment after a good run) swapped in.
func faceLayerNames(_ layers: [String], happy: Bool) -> [String] {
    guard happy, layers.first?.contains("-idle-") == true else { return layers }
    return layers.map { name in
        guard let range = name.range(of: "-idle-") else { return name }
        return name.replacingCharacters(in: range, with: "-happy-")
    }
}

struct FaceLayer {
    let image: UIImage
    let eyes: Bool
    let eyeMiddle: CGFloat
}

private enum FaceLayers {
    /// The names drawn and their layers, or nil layers when any of them can't be read. A happy face falls back to the
    /// normal layers when one of its own is missing.
    static func load(_ names: [String], happy: Bool) -> (names: [String], layers: [FaceLayer]?) {
        let wanted = faceLayerNames(names, happy: happy)
        let loaded = wanted.map(layer)
        if wanted != names && loaded.contains(where: { $0 == nil }) {
            let plain = names.map(layer)
            return (names, plain.isEmpty || plain.contains(where: { $0 == nil }) ? nil : plain.compactMap { $0 })
        }
        return (wanted, loaded.isEmpty || loaded.contains(where: { $0 == nil }) ? nil : loaded.compactMap { $0 })
    }

    private final class Box {
        let layer: FaceLayer
        init(_ layer: FaceLayer) { self.layer = layer }
    }

    private static let cache: NSCache<NSString, Box> = {
        let cache = NSCache<NSString, Box>()
        cache.countLimit = 96
        cache.totalCostLimit = 8 * 1024 * 1024
        return cache
    }()

    private static func layer(_ name: String) -> FaceLayer? {
        let key = name as NSString
        if let cached = cache.object(forKey: key) { return cached.layer }
        guard let url = Bundle.main.resourceURL?.appendingPathComponent("bot-faces").appendingPathComponent(name),
              let source = CGImageSourceCreateWithURL(url as CFURL, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else { return nil }
        let layer = FaceLayer(image: UIImage(cgImage: image), eyes: name.contains("-eyes-"), eyeMiddle: eyeMiddle(image))
        cache.setObject(Box(layer), forKey: key, cost: image.width * image.height * 4)
        return layer
    }

    /// The vertical middle of what a layer draws (its eyes, for an eye layer), as a fraction of its height.
    private static func eyeMiddle(_ image: CGImage) -> CGFloat {
        let w = image.width, h = image.height
        var pixels = [UInt8](repeating: 0, count: w * h * 4)
        let drawn: Bool = pixels.withUnsafeMutableBytes { buffer in
            guard let context = CGContext(data: buffer.baseAddress, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                                          space: CGColorSpaceCreateDeviceRGB(),
                                          bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return false }
            context.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
            return true
        }
        guard drawn else { return 0.6 }
        var top = h
        var bottom = -1
        for y in 0..<h {
            for x in 0..<w where pixels[(y * w + x) * 4 + 3] > 40 {
                if y < top { top = y }
                bottom = y
                break
            }
        }
        return bottom < 0 ? 0.6 : CGFloat(top + bottom + 1) / 2 / CGFloat(h)
    }
}

/// Where a face is at one moment: how open its eyes are, where they look, and how the whole face leans, hops and breathes.
struct FacePose {
    var open: Float = 1
    var lookX: Float = 0
    var lookY: Float = 0
    var roll: Float = 0
    var hop: Float = 0
    var squash: Float = 1
    /// The paused z: how far through its float (0 to 1), or 1 resting.
    var z: Float = 1
}

/// One face's motion: a port of desktop's `FaceMotion` (facePoses.ts), as BotFace.kt runs it, for a picture that can
/// only lean, hop, breathe and move its eyes. Each face starts at its own phase so a list doesn't move in step.
final class FaceAnimator {
    private var random: JavaRandom
    private let t0: Float
    private var blinkAt: Float
    private var nextGaze: Float = 0
    private var gaze: Float = 0
    private var gazeY: Float = 0
    private var lookX: Float = 0
    private var lookY: Float = 0
    private var last: Float = -1
    private var state = "idle"
    private var since: Float = 0
    private(set) var now: Float = 0

    init(seed: Int32) {
        var random = JavaRandom(seed: Int64(seed))
        t0 = random.range(0, 40)
        blinkAt = random.range(0.5, 3)
        self.random = random
    }

    private func rnd(_ a: Float, _ b: Float) -> Float { random.range(a, b) }

    func set(_ state: String, _ t: Float) {
        guard state != self.state else { return }
        self.state = state
        since = t
    }

    /// When the next frame that changes anything is due, for faces that only blink.
    func nextChange(_ t: Float) -> Float { t < blinkAt ? blinkAt - t : 0 }

    func pose(_ t: Float, _ motion: FaceMotion) -> FacePose {
        now = t
        if motion == .still { return FacePose(z: 1) }
        let dt = last < 0 ? 0 : min(max(t - last, 0), 0.1)
        last = t
        let tt = t + t0
        let a = t - since
        var targetX: Float = 0
        var targetY: Float = 0
        var roll: Float = 0
        var hop: Float = 0
        let live = motion == .live
        // Breathing belongs to a live face: one that only blinks is drawn only while it blinks.
        var squash: Float = live ? 1 + 0.012 * sin(tt * 2.1) : 1
        var z: Float = 1
        if live {
            switch state {
            case "idle":
                if t > nextGaze {
                    gaze = random.nextFloat() < 0.3 ? 0 : rnd(-0.7, 0.7)
                    gazeY = rnd(-0.1, 0.12)
                    nextGaze = t + rnd(1.6, 3.6)
                }
                targetX = gaze
                targetY = gazeY
                roll = sin(tt * 0.7) * 0.04
            case "working":
                // Reading the laptop: across in 85% of 1.9 s, back in the rest, with a small typing bob.
                let ph = tt.truncatingRemainder(dividingBy: 1.9) / 1.9
                targetX = ph < 0.85 ? -0.55 + 1.1 * ph / 0.85 : 0.55 - 1.1 * (ph - 0.85) / 0.15
                targetY = -0.045
                hop = 0.006 * sin(tt * 7)
            case "needs_you":
                // Two hops every three seconds, and a wave of the whole face.
                let c = a.truncatingRemainder(dividingBy: 3)
                for start: Float in [0, 0.5] {
                    let (h, q) = Self.hopAt((c - start) / 0.42)
                    hop += h * 0.08
                    squash *= q
                }
                roll = 0.04 * sin(tt * 2)
                targetY = 0.02
            case "stuck":
                targetX = sin(tt * 0.8) > 0 ? 0.3 : -0.3
                let c = tt.truncatingRemainder(dividingBy: 4.5)
                if c < 0.45 { roll += 0.035 * sin(tt * 45) * sin(Float.pi * c / 0.45) }
            case "paused":
                squash = 1 + 0.035 * sin(tt * 1.6)
                // The z floats up three times when the bot pauses, in steps, then rests visible.
                z = a < 7.8 ? Float(Int(a.truncatingRemainder(dividingBy: 2.6) / 2.6 * 16)) / 16 : 1
            case "happy":
                let (h, q) = Self.hopAt(a.truncatingRemainder(dividingBy: 1.5) / 0.4)
                hop += h * 0.05
                squash *= q
                roll = 0.1 * sin(tt * 3.4)
            default:
                break
            }
        }
        let k = 1 - exp(-dt * 9)
        lookX += (targetX - lookX) * k
        lookY += (targetY - lookY) * k
        var open: Float = 1
        if Self.blinking.contains(state) {
            if t > blinkAt + 0.17 { blinkAt = t + (random.nextFloat() < 0.2 ? 0.25 : rnd(2.2, 5)) }
            let u = (t - blinkAt) / 0.17
            if u > 0 && u < 1 { open = 1 - 0.95 * sin(Float.pi * u) }
        }
        return FacePose(open: open, lookX: lookX, lookY: lookY, roll: roll, hop: hop, squash: squash, z: z)
    }

    /// States whose eyes are open, so they blink.
    private static let blinking: Set<String> = ["idle", "working", "needs_you", "stuck"]

    /// Desktop's hop: a crouch, a stretched flight and a landing squash. Returns height 0...1 and vertical scale.
    private static func hopAt(_ u: Float) -> (Float, Float) {
        if u < 0 || u > 1.3 { return (0, 1) }
        if u < 0.18 { return (0, 1 - 0.13 * sin(Float.pi * u / 0.18)) }
        if u < 1 {
            let v = (u - 0.18) / 0.82
            return (sin(Float.pi * v), 1 + 0.07 * sin(Float.pi * v))
        }
        return (0, 1 - 0.11 * sin(Float.pi * (u - 1) / 0.3))
    }
}

/// java.util.Random, so a face starts at the same phase as on Android.
struct JavaRandom {
    private var seed: UInt64
    private static let multiplier: UInt64 = 0x5DEECE66D
    private static let mask: UInt64 = (1 << 48) - 1

    init(seed: Int64) {
        self.seed = (UInt64(bitPattern: seed) ^ Self.multiplier) & Self.mask
    }

    private mutating func next(_ bits: Int) -> Int32 {
        seed = (seed &* Self.multiplier &+ 0xB) & Self.mask
        return Int32(truncatingIfNeeded: Int64(bitPattern: seed) >> (48 - bits))
    }

    mutating func nextFloat() -> Float { Float(next(24)) / Float(1 << 24) }

    mutating func range(_ a: Float, _ b: Float) -> Float { a + nextFloat() * (b - a) }
}

/// Java's String.hashCode, the seed Android uses for a face.
func javaHash(_ text: String) -> Int32 {
    var hash: Int32 = 0
    for unit in text.utf16 { hash = 31 &* hash &+ Int32(unit) }
    return hash
}

private extension GraphicsContext {
    /// Leans, hops and breathes the whole face about its feet.
    mutating func pose(_ pose: FacePose, _ size: CGSize) {
        let feet = CGPoint(x: size.width / 2, y: size.height * 0.92)
        translateBy(x: 0, y: -CGFloat(pose.hop) * size.height)
        translateBy(x: feet.x, y: feet.y)
        rotate(by: .radians(Double(pose.roll)))
        scaleBy(x: 1 / CGFloat(pose.squash.squareRoot()), y: CGFloat(pose.squash))
        translateBy(x: -feet.x, y: -feet.y)
    }

    func drawLayer(_ layer: FaceLayer, _ pose: FacePose, _ size: CGSize) {
        let rect = CGRect(origin: .zero, size: size)
        let image = resolve(Image(uiImage: layer.image).interpolation(.high))
        guard layer.eyes else {
            draw(image, in: rect)
            return
        }
        var eyes = self
        let middle = size.height * layer.eyeMiddle
        eyes.translateBy(x: CGFloat(pose.lookX) * size.width * 0.05, y: -CGFloat(pose.lookY) * size.height * 0.12)
        eyes.translateBy(x: size.width / 2, y: middle)
        eyes.scaleBy(x: 1, y: CGFloat(max(pose.open, 0.05)))
        eyes.translateBy(x: -size.width / 2, y: -middle)
        eyes.draw(image, in: rect)
    }

    /// Desktop's sleep mark: a small z at the top right, floating up and fading while it rises.
    func drawSleepMark(_ progress: CGFloat, _ size: CGSize) {
        let u = min(max(progress, 0), 1)
        let alpha = u >= 1 ? 0.9 : (u < 0.3 ? u / 0.3 * 0.95 : 0.95 * (1 - (u - 0.3) / 0.7))
        let unit = min(size.width, size.height)
        let side = unit * 0.16
        let origin = CGPoint(x: unit * 0.74 + (u < 1 ? u * unit * 0.06 : 0), y: unit * 0.04 - (u < 1 ? (u - 0.5) * unit * 0.12 : 0))
        var z = Path()
        z.move(to: origin)
        z.addLine(to: CGPoint(x: origin.x + side, y: origin.y))
        z.addLine(to: CGPoint(x: origin.x, y: origin.y + side))
        z.addLine(to: CGPoint(x: origin.x + side, y: origin.y + side))
        stroke(z, with: .color(color(0xB8A9F6).opacity(alpha)),
               style: StrokeStyle(lineWidth: unit * 0.035, lineCap: .round, lineJoin: .round))
    }
}

/// The look fields the flat face uses, read like desktop's normalizeBotLook.
struct FaceLook {
    var colour: UInt32 = 0xFF5245
    var accessory: UInt32?
    var mousse = false
    var whiteEyes = false
    var state = "idle"

    private static let colours: [String: UInt32] = [
        "coral": 0xFF5245, "orange": 0xFF7414, "yellow": 0xFFC414, "green": 0x22D36F,
        "teal": 0x00B8A3, "blue": 0x2B74FF, "purple": 0x9150FF, "pink": 0xFF3D9E,
    ]
    private static let accessories: [String: UInt32] = [
        "headphones": 0x232327, "glasses": 0x1C1C1F, "beret": 0x232326, "goggles": 0x7A4A2E,
        "beanie": 0x8E8A86, "cap": 0x2B3F6E, "crown": 0xE8B931, "bow_tie": 0x1E1E22,
        "scarf": 0xB8323F, "chef_hat": 0xF3F1EC, "hood": 0x8F939C,
    ]

    init(appearance: String, state: String) {
        let look = (try? JSONSerialization.jsonObject(with: Data(appearance.utf8))) as? [String: Any] ?? [:]
        colour = (look["colour"] as? String).flatMap { Self.colours[$0] } ?? 0xFF5245
        accessory = (look["accessory"] as? String).flatMap { Self.accessories[$0] }
        mousse = look["kind"] as? String == "mousse"
        switch look["eyeColour"] as? String {
        case "white": whiteEyes = true
        case "black": whiteEyes = false
        default: whiteEyes = mousse && Self.whiteEyesSuit(colour)
        }
        self.state = state
    }

    /// Desktop's whiteEyesSuit: white eyes when the body colour at eye height has luminance under 0.3.
    private static func whiteEyesSuit(_ rgb: UInt32) -> Bool {
        let lin = [16, 8, 0].map { shift -> Double in
            let c = Double((rgb >> UInt32(shift)) & 255) / 255 * 0.89
            return c <= 0.03928 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2] < 0.3
    }
}

private func color(_ rgb: UInt32) -> Color {
    Color(red: Double((rgb >> 16) & 255) / 255, green: Double((rgb >> 8) & 255) / 255, blue: Double(rgb & 255) / 255)
}

/// Desktop's flat face on its 40-unit grid; `open` closes the eyes for a blink.
enum FlatFace {
    static func draw(_ look: FaceLook, open: CGFloat, in base: GraphicsContext, size canvas: CGSize) {
        var context = base
        let unit = min(canvas.width, canvas.height) / 40
        context.scaleBy(x: unit, y: unit)
        let body = color(look.colour)
        let asleep = look.state == "paused" || look.state == "happy"
        let tall = look.state == "needs_you"
        let blink = max(open, 0.08)
        func circle(_ x: CGFloat, _ y: CGFloat, _ r: CGFloat) -> Path { Path(ellipseIn: CGRect(x: x - r, y: y - r, width: r * 2, height: r * 2)) }
        func eyes(_ ink: Color, _ left: CGFloat, _ right: CGFloat, _ y: CGFloat, _ rx: CGFloat, _ ry: CGFloat) {
            if asleep {
                var lines = Path()
                lines.move(to: CGPoint(x: left - 2, y: y + 0.5)); lines.addLine(to: CGPoint(x: left + 1.5, y: y + 0.5))
                lines.move(to: CGPoint(x: right - 1.5, y: y + 0.5)); lines.addLine(to: CGPoint(x: right + 2, y: y + 0.5))
                context.stroke(lines, with: .color(ink), style: StrokeStyle(lineWidth: 1.6, lineCap: .round))
            } else {
                for x in [left, right] { context.fill(Path(ellipseIn: CGRect(x: x - rx, y: y - ry, width: rx * 2, height: ry * 2)), with: .color(ink)) }
            }
        }
        if look.mousse {
            let rgb = [CGFloat((look.colour >> 16) & 255) / 255, CGFloat((look.colour >> 8) & 255) / 255, CGFloat(look.colour & 255) / 255]
            func mix(_ to: [CGFloat], _ t: CGFloat) -> Color {
                Color(red: Double(rgb[0] + (to[0] - rgb[0]) * t), green: Double(rgb[1] + (to[1] - rgb[1]) * t), blue: Double(rgb[2] + (to[2] - rgb[2]) * t))
            }
            let white: [CGFloat] = [1, 1, 1], black: [CGFloat] = [0, 0, 0]
            let deep = [rgb[0] * 0.3, rgb[1] * 0.26, rgb[2] * 0.38]
            let gradient = Gradient(stops: [
                .init(color: mix(white, 0.5), location: 0), .init(color: mix(white, 0.62), location: 0.35),
                .init(color: mix(white, 0.3), location: 0.55), .init(color: mix(black, 0.14), location: 0.78),
                .init(color: mix(deep, 0.7), location: 1),
            ])
            context.fill(polyline(mousseBody), with: .linearGradient(gradient, startPoint: CGPoint(x: 0, y: 3), endPoint: CGPoint(x: 0, y: 36.6)))
            context.stroke(polyline(mousseGlass), with: .color(mix(black, 0.24)), style: StrokeStyle(lineWidth: 0.9, lineJoin: .round))
            var rim = Path()
            rim.move(to: CGPoint(x: 7.4, y: 12.3)); rim.addLine(to: CGPoint(x: 32.6, y: 12.3))
            context.stroke(rim, with: .color(mix(white, 0.35)), style: StrokeStyle(lineWidth: 1.1, lineCap: .round))
            eyes(look.whiteEyes ? .white : color(0x0E0B14), 16.7, 23.3, 29.2, 1.9, (tall ? 3.2 : 2.6) * blink)
        } else {
            context.fill(circle(10, 11, 7), with: .color(body))
            context.fill(circle(30, 11, 7), with: .color(body))
            context.fill(circle(20, 23, 14), with: .color(body))
            eyes(look.whiteEyes ? color(0xF2F2F0) : color(0x1C1C1F), 15.5, 24.5, 21.5, 1.8, (tall ? 3 : 2.4) * blink)
            context.fill(circle(20, 27, 1.3), with: .color(color(0x1C1C1F)))
        }
        if let accessory = look.accessory {
            context.fill(circle(33, 33, 5), with: .color(color(accessory)))
            context.stroke(circle(33, 33, 5), with: .color(.white), lineWidth: 1.5)
        }
    }

    private static func polyline(_ points: [CGFloat]) -> Path {
        var path = Path()
        for i in stride(from: 0, to: points.count, by: 2) {
            let point = CGPoint(x: points[i], y: points[i + 1])
            if i == 0 { path.move(to: point) } else { path.addLine(to: point) }
        }
        return path
    }
}

private let mousseBody: [CGFloat] = [20, 36.6, 23.6, 36.2, 27, 35.5, 29.8, 33.8, 31.6, 31.2, 32.6, 27.9, 32.8, 24.4, 32.5, 21.1, 32.1, 18.2, 31.4, 16.8, 30.7, 15.5, 29.3, 14.2, 27.8, 13.2, 27, 12.4, 26.7, 11.4, 26.1, 10.6, 25.2, 9.6, 24.1, 8.8, 23.2, 7.9, 22.5, 6.9, 22.2, 6.1, 22.2, 5.1, 22.8, 4.2, 23.3, 3.5, 23, 3.1, 22.1, 3.5, 21.2, 4.2, 20.3, 5.1, 19.6, 6.1, 18.9, 6.9, 18.4, 7.9, 18, 8.8, 18, 9.6, 17.8, 10.6, 17.5, 11.4, 16.6, 12.4, 15.2, 13.2, 13.1, 14.2, 10.5, 15.5, 8.9, 16.8, 7.9, 18.2, 7.5, 21.1, 7.2, 24.4, 7.4, 27.9, 8.4, 31.2, 10.2, 33.8, 13, 35.5, 16.4, 36.2, 20, 36.6]
private let mousseGlass: [CGFloat] = [7.8, 12.3, 7.6, 15.1, 7.1, 17.8, 6.6, 20.4, 6.3, 23.6, 6.4, 25.9, 6.7, 28.6, 7.6, 31.2, 9.2, 33.5, 11, 35.1, 15.1, 36.6, 20, 37, 24.9, 36.6, 29, 35.1, 30.8, 33.5, 32.4, 31.2, 33.3, 28.6, 33.6, 25.9, 33.7, 23.6, 33.4, 20.4, 32.9, 17.8, 32.4, 15.1, 32.2, 12.3]
