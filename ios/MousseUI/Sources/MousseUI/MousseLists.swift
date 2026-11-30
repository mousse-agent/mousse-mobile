import SwiftUI

/// A thread's status as desktop shows it: a word, its tone, and its mark (a spinner when `icon` is nil).
public struct ThreadStatus {
    public let label: String
    public let tone: Tone
    public let icon: MousseIcon?

    public init(label: String, tone: Tone, icon: MousseIcon?) {
        self.label = label
        self.tone = tone
        self.icon = icon
    }
}

public struct StatusMark: View {
    public let status: ThreadStatus

    public init(status: ThreadStatus) {
        self.status = status
    }

    public var body: some View {
        if let icon = status.icon {
            IconView(icon: icon, size: 13, color: status.tone.color, weight: 2.2)
        } else {
            Spinner(size: 12, color: status.tone.color)
        }
    }
}

private let isoFormatter: ISO8601DateFormatter = {
    let formatter = ISO8601DateFormatter()
    formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    return formatter
}()
private let isoPlain = ISO8601DateFormatter()

/// "now", "5m", "3h", "2d", or a short date, like desktop's thread ages.
public func relativeAge(_ iso: String?, now: Date = Date()) -> String? {
    guard let iso, let date = isoFormatter.date(from: iso) ?? isoPlain.date(from: iso) else { return nil }
    let minutes = Int(now.timeIntervalSince(date) / 60)
    switch minutes {
    case ..<1: return "now"
    case ..<60: return "\(minutes)m"
    case ..<(24 * 60): return "\(minutes / 60)h"
    case ..<(7 * 24 * 60): return "\(minutes / (24 * 60))d"
    default: return date.formatted(.dateTime.day().month(.abbreviated))
    }
}
