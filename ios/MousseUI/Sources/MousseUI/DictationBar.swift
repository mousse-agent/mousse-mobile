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

/// The composer's row while dictating, as desktop's recorder: a still red dot, the time listened, the microphone's
/// level as a wave across the width, then Cancel (drops what was heard) and Done (keeps it). `levels` are recent
/// loudness values from 0 to 1, oldest first, one bar each; `seconds` is the time listened so far. With motion held
/// still the bars keep one shape and only rise and fall with the voice. Done waits while `finishing`.
public struct ListeningBar: View {
    let seconds: Int
    let levels: [Float]
    let finishing: Bool
    let onCancel: () -> Void
    let onDone: () -> Void

    public init(seconds: Int, levels: [Float], finishing: Bool = false, onCancel: @escaping () -> Void,
                onDone: @escaping () -> Void) {
        self.seconds = seconds
        self.levels = levels
        self.finishing = finishing
        self.onCancel = onCancel
        self.onDone = onDone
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
                LevelWave(levels: levels, color: MousseColor.textSecondary)
                    .frame(height: 24)
                    .frame(maxWidth: .infinity)
            }
            .padding(.leading, MousseTokens.space3)
            .padding(.trailing, MousseTokens.space2)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Listening, \(spokenTime(seconds))")
            IconButton(icon: MousseIcons.close, label: "Cancel dictation", size: 18, action: onCancel)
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
        .frame(minHeight: 44)
    }
}

/// The level wave: one rounded bar per value, newest on the right, the oldest fading out on the left. With motion
/// held still the bars stay in one shape scaled by the loudest recent value.
private struct LevelWave: View {
    let levels: [Float]
    let color: Color
    @MotionStill private var still

    /// Height of a bar at silence, as a share of the full height (desktop's REST).
    private static let rest: CGFloat = 0.12

    /// The still wave's shape: a hump with some ripple, so it reads as sound rather than a bar chart (desktop's).
    private static func stillShape(_ index: Int, _ bars: Int) -> CGFloat {
        let hump = sin(Double.pi * (Double(index) + 0.5) / Double(bars))
        let ripple = 0.75 + 0.25 * sin(Double(index) * 1.7) * cos(Double(index) * 0.6)
        return CGFloat(hump * ripple)
    }

    var body: some View {
        let still = self.still
        Canvas { context, size in
            let bars = levels.count
            guard bars > 0 else { return }
            let pitch = size.width / CGFloat(bars)
            let width = min(3, pitch * 0.6)
            let peak = still ? CGFloat(levels.suffix(4).max() ?? 0) : 0
            for index in 0..<bars {
                let value = min(1, max(0, still ? peak * Self.stillShape(index, bars) : CGFloat(levels[index])))
                let height = size.height * (Self.rest + (1 - Self.rest) * value)
                // The left fifth fades in, as desktop's mask does, so old bars leave quietly.
                let fade = still ? 1 : min(1, (CGFloat(index) + 0.5) / (CGFloat(bars) * 0.2))
                let bar = CGRect(x: CGFloat(index) * pitch + (pitch - width) / 2, y: (size.height - height) / 2,
                                 width: width, height: height)
                context.fill(Path(roundedRect: bar, cornerRadius: width / 2), with: .color(color.opacity(fade)))
            }
        }
        .accessibilityHidden(true)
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
