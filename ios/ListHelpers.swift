import SwiftUI

// Helpers the home, Settings and the thread screens share: thread status marks, ages, and computer and call failure words.

struct ThreadStatus {
    let label: String
    let tone: Tone
    let icon: MousseIcon?

    /// The core's activity words, shown with desktop's status marks.
    init?(activity: String?) {
        switch activity {
        case "Working": (label, tone, icon) = ("Working", .running, nil)
        case "Input": (label, tone, icon) = ("Needs you", .needsYou, MousseIcons.question)
        case "Waiting": (label, tone, icon) = ("Waiting", .neutral, MousseIcons.info)
        case "Paused": (label, tone, icon) = ("Paused", .warning, MousseIcons.info)
        case "Done": (label, tone, icon) = ("Done", .success, MousseIcons.check)
        case "Failed": (label, tone, icon) = ("Failed", .danger, MousseIcons.alert)
        case let other?: (label, tone, icon) = (other, .neutral, nil)
        case nil: return nil
        }
    }
}

struct StatusMark: View {
    let status: ThreadStatus
    var body: some View {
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
func relativeAge(_ iso: String?, now: Date = Date()) -> String? {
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

extension ComputerStatusKind {
    var label: String {
        switch self {
        case .online: return "Connected"
        case .connecting: return "Connecting"
        case .offline: return "Offline"
        // Refused at the connection: the computer removed this phone's pairing.
        case .accessDenied: return "No longer accepts this phone"
        case .updateNeeded: return "Update needed"
        }
    }

    var tone: Tone {
        switch self {
        case .online: return .success
        case .connecting: return .warning
        case .offline: return .neutral
        case .accessDenied, .updateNeeded: return .danger
        }
    }
}

extension CallFailureKind {
    var label: String {
        switch self {
        case .connecting: return "Connecting"
        case .offline: return "Offline"
        case .busy: return "Busy"
        case .didNotAnswer: return "Didn’t answer"
        case .accessDenied: return "Access denied"
        case .updateNeeded: return "Update needed"
        case .mayHaveHappened: return "May have happened"
        }
    }

    var tone: Tone {
        switch self {
        case .connecting, .busy: return .warning
        case .offline, .didNotAnswer: return .neutral
        default: return .danger
        }
    }

    var icon: MousseIcon {
        switch self {
        case .accessDenied: return MousseIcons.lock
        case .updateNeeded: return MousseIcons.refresh
        case .offline, .didNotAnswer, .connecting: return MousseIcons.offline
        default: return MousseIcons.alert
        }
    }
}
