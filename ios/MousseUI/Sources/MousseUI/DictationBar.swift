import SwiftUI

/// 0:07, 1:23, 12:05: minutes and seconds listened, as desktop's recorder shows them.
public func listeningTime(_ seconds: Int) -> String {
    let whole = max(0, seconds)
    return "\(whole / 60):" + String(format: "%02d", whole % 60)
}

/// The same time for VoiceOver: "7 seconds", "1 minute 23 seconds".
private func spokenTime(_ seconds: Int) -> String {
    let whole = max(0, seconds)
    let minutes = whole / 60
    let rest = whole % 60
    let secondsText = rest == 1 ? "1 second" : "\(rest) seconds"
    if minutes == 0 { return secondsText }
    let minutesText = minutes == 1 ? "1 minute" : "\(minutes) minutes"
    return rest == 0 ? minutesText : "\(minutesText) \(secondsText)"
}

/// The microphone's loudness for the listening wave. The recognizer's callback `report`s levels from 0 to 1 whenever it
/// has one (per audio buffer on iOS); the wave calls `advance` once per display frame and reads `level` and `bar`. It is
/// a plain class, not published state, so a report never makes SwiftUI work out a view again: only the wave's drawing
/// reads it.
///
/// Each frame the shown level follows the reports with a fast attack and a slower decay, and a report counts as a peak
/// that fades on its own, so a recognizer that goes quiet between sentences lets the wave settle. Every `slot` the
/// loudest level of that slot becomes a bar; bars scroll left continuously between slots, so the wave moves at the
/// display's own rate (60 or 120 fps) rather than in steps.
public final class LevelMeter {
    /// The bars across the wave: about 2.5 s at `slot` each.
    public static let waveBars = 36
    public static let waveSlot: TimeInterval = 0.070
    private static let attack: Double = 0.045
    private static let decay: Double = 0.16
    private static let peakFade: Double = 0.22

    public let bars: Int
    private let slot: TimeInterval
    private var history: [CGFloat]
    private var newest = 0
    private var target: CGFloat = 0
    private var shown: CGFloat = 0
    private var slotPeak: CGFloat = 0
    private var slotStart: TimeInterval = 0
    private var lastFrame: TimeInterval?
    /// A still preview: it never moves.
    public private(set) var frozen = false

    public init(bars: Int = LevelMeter.waveBars, slot: TimeInterval = LevelMeter.waveSlot) {
        self.bars = max(1, bars)
        self.slot = slot
        history = Array(repeating: 0, count: max(1, bars))
    }

    /// A still meter showing `levels` (oldest first), for the gallery and pictures.
    public static func preview(_ levels: [Float]) -> LevelMeter {
        let meter = LevelMeter(bars: max(1, levels.count))
        for (index, value) in levels.enumerated() { meter.history[index] = CGFloat(min(1, max(0, value))) }
        meter.newest = max(0, levels.count - 1)
        meter.shown = CGFloat(min(1, max(0, levels.last ?? 0)))
        meter.frozen = true
        return meter
    }

    /// The shown level now, smoothed.
    public var level: CGFloat { shown }

    /// A new level from the microphone, 0 to 1.
    public func report(_ level: Float) {
        guard !frozen else { return }
        target = max(target, CGFloat(min(1, max(0, level))))
    }

    /// Back to silence, for a new session.
    public func reset() {
        history = Array(repeating: 0, count: bars)
        target = 0
        shown = 0
        slotPeak = 0
        lastFrame = nil
        frozen = false
    }

    /// Moves the wave to the frame at `time` (seconds on any steady clock). Returns how far into the current slot it is,
    /// from 0 to 1.
    @discardableResult
    public func advance(_ time: TimeInterval) -> CGFloat {
        guard !frozen else { return 0 }
        if lastFrame == nil || time - (lastFrame ?? time) > 0.5 {
            // The first frame, or back after a long pause (off screen): start the clock again, without a burst of bars.
            lastFrame = time
            slotStart = time
        }
        let seconds = max(0, time - (lastFrame ?? time))
        lastFrame = time
        let rate = target > shown ? Self.attack : Self.decay
        shown += (target - shown) * CGFloat(1 - exp(-seconds / rate))
        // A report is a peak that fades from when it came, so this frame still sees it whole.
        target *= CGFloat(exp(-seconds / Self.peakFade))
        slotPeak = max(slotPeak, shown)
        while time - slotStart >= slot {
            newest = (newest + 1) % bars
            history[newest] = slotPeak
            slotPeak = shown
            slotStart += slot
        }
        return CGFloat(min(1, max(0, (time - slotStart) / slot)))
    }

    /// A finished bar: 0 is the newest, `bars - 1` the oldest.
    public func bar(_ age: Int) -> CGFloat {
        history[((newest - age) % bars + bars) % bars]
    }
}

/// The composer's row while dictating, as desktop's recorder: a still red dot, the time listened, the microphone's
/// level as a wave across the width, then Cancel (drops what was heard). Done is the round button beside the composer;
/// pass `onDone` to show it here too, as desktop's recorder does. `seconds` is the time listened so far. With motion held
/// still the bars keep one shape and only rise and fall with the voice. Done waits while `finishing`.
public struct ListeningBar: View {
    let seconds: Int
    let meter: LevelMeter
    let onCancel: () -> Void
    let onDone: (() -> Void)?
    let finishing: Bool

    public init(seconds: Int, meter: LevelMeter, onCancel: @escaping () -> Void, onDone: (() -> Void)? = nil,
                finishing: Bool = false) {
        self.seconds = seconds
        self.meter = meter
        self.onCancel = onCancel
        self.onDone = onDone
        self.finishing = finishing
    }

    public var body: some View {
        HStack(spacing: 0) {
            HStack(spacing: 10) {
                // Desktop's dot: still, with a soft ring. The wave already shows the microphone is live.
                ZStack {
                    Circle().fill(MousseColor.danger.opacity(0.18)).frame(width: 13, height: 13)
                    Circle().fill(MousseColor.danger).frame(width: 7, height: 7)
                }
                Text(listeningTime(seconds))
                    .font(MousseType.subhead.monospacedDigit())
                    .foregroundStyle(MousseColor.text)
                    .lineLimit(1)
                    .frame(minWidth: 34, alignment: .leading)
                LevelWave(meter: meter, color: MousseColor.textSecondary)
                    .frame(height: 24)
                    .frame(maxWidth: .infinity)
            }
            .padding(.leading, MousseTokens.space3)
            .padding(.trailing, MousseTokens.space2)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Listening, \(spokenTime(seconds))")
            IconButton(icon: MousseIcons.close, label: "Cancel dictation", size: 18, action: onCancel)
            if let onDone {
                Button(action: onDone) {
                    ZStack {
                        // Desktop's Done: the text colour filled, the check in the surface colour.
                        Circle().fill(finishing ? MousseColor.text.opacity(0.12) : MousseColor.text)
                        if finishing {
                            Spinner(size: 16, color: MousseColor.textSecondary)
                        } else {
                            IconView(icon: MousseIcons.check, size: 18, color: MousseColor.raised, weight: 2.4)
                        }
                    }
                    .frame(width: MousseTokens.sendButton, height: MousseTokens.sendButton)
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(finishing)
                .accessibilityLabel("Done")
            }
        }
        .frame(minHeight: MousseTokens.touch)
    }
}

/// The level wave: one rounded bar per slot, newest on the right, scrolling left smoothly and fading out on the left.
/// A display-rate timeline moves the meter and draws it, so it redraws every frame without anything else being laid out
/// again. With motion held still the bars stay in one shape scaled by the level.
public struct LevelWave: View {
    let meter: LevelMeter
    let color: Color
    @MotionStill private var still

    public init(meter: LevelMeter, color: Color) {
        self.meter = meter
        self.color = color
    }

    /// Height of a bar at silence, as a share of the full height (desktop's REST).
    private static let rest: CGFloat = 0.12

    /// The still wave's shape: a hump with some ripple, so it reads as sound rather than a bar chart (desktop's).
    private static func stillShape(_ index: Int, _ bars: Int) -> CGFloat {
        let hump = sin(Double.pi * (Double(index) + 0.5) / Double(bars))
        let ripple = 0.75 + 0.25 * sin(Double(index) * 1.7) * cos(Double(index) * 0.6)
        return CGFloat(hump * ripple)
    }

    public var body: some View {
        let still = self.still
        let meter = self.meter
        let color = self.color
        TimelineView(.animation(minimumInterval: still ? 1.0 / 15 : nil, paused: meter.frozen)) { timeline in
            let into = meter.advance(timeline.date.timeIntervalSinceReferenceDate)
            Canvas { context, size in
                Self.draw(meter, into: into, still: still, color: color, in: &context, size: size)
            }
        }
        .accessibilityHidden(true)
    }

    private static func draw(_ meter: LevelMeter, into: CGFloat, still: Bool, color: Color, in context: inout GraphicsContext,
                             size: CGSize) {
        let bars = meter.bars
        let pitch = size.width / CGFloat(bars)
        let width = min(3, pitch * 0.6)
        func bar(center: CGFloat, value: CGFloat, alpha: CGFloat) {
            let height = size.height * (rest + (1 - rest) * min(1, max(0, value)))
            let rect = CGRect(x: center - width / 2, y: (size.height - height) / 2, width: width, height: height)
            context.fill(Path(roundedRect: rect, cornerRadius: width / 2), with: .color(color.opacity(alpha)))
        }
        if still {
            let loud = meter.level
            for index in 0..<bars {
                bar(center: CGFloat(index) * pitch + pitch / 2, value: loud * stillShape(index, bars), alpha: 1)
            }
            return
        }
        // The bar still filling enters from the right edge as its slot passes; the finished ones move left with it.
        for age in -1..<bars {
            let value = age < 0 ? meter.level : meter.bar(age)
            let center = size.width - pitch * (CGFloat(age) + 1 + into) + pitch / 2
            if center < -pitch || center > size.width + pitch / 2 { continue }
            // The left fifth fades in, as desktop's mask does, so old bars leave quietly.
            bar(center: center, value: value, alpha: min(1, max(0, center / (size.width * 0.2))))
        }
    }
}

/// The composer's microphone: a 44pt target with the mic icon. While `listening` it shows the accent, with a soft
/// ring that breathes unless motion is held still. Its spoken label is always "Dictate"; listening is its value.
public struct MicButton: View {
    let listening: Bool
    let enabled: Bool
    let action: () -> Void
    @MotionStill private var still

    public init(listening: Bool, enabled: Bool = true, action: @escaping () -> Void) {
        self.listening = listening
        self.enabled = enabled
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            ZStack {
                if listening {
                    if still {
                        Circle().fill(MousseColor.accentTint).frame(width: MousseTokens.sendButton, height: MousseTokens.sendButton)
                    } else {
                        TimelineView(.animation(minimumInterval: 1.0 / 30)) { timeline in
                            let t = timeline.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 2.2) / 1.1
                            let grow = CGFloat(t <= 1 ? t : 2 - t)
                            ZStack {
                                Circle().fill(MousseColor.accent.opacity(0.16 * (1 - grow)))
                                    .frame(width: MousseTokens.sendButton + 10 * grow, height: MousseTokens.sendButton + 10 * grow)
                                Circle().fill(MousseColor.accentTint).frame(width: MousseTokens.sendButton, height: MousseTokens.sendButton)
                            }
                        }
                    }
                }
                IconView(icon: MousseIcons.mic, size: listening ? 20 : 22,
                         color: !enabled ? MousseColor.textSecondary.opacity(0.4)
                             : listening ? MousseColor.accentText : MousseColor.textSecondary)
            }
            .frame(width: 44, height: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!enabled)
        .accessibilityLabel("Dictate")
        .accessibilityValue(listening ? "Listening" : "")
        .accessibilityAddTraits(listening ? .isSelected : [])
    }
}
