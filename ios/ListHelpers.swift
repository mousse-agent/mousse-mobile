import SwiftUI

// The core's enums in the UI library's words: a thread's activity as a status mark, and computer and call failure
// kinds as labels, tones and icons. The marks themselves (ThreadStatus, StatusMark) live in MousseUI.

extension ThreadStatus {
    /// The core's activity words, shown with desktop's status marks.
    init?(activity: String?) {
        switch activity {
        case "Working": self.init(label: "Working", tone: .running, icon: nil)
        case "Input": self.init(label: "Needs you", tone: .needsYou, icon: MousseIcons.needsInput)
        case "Waiting": self.init(label: "Waiting", tone: .neutral, icon: MousseIcons.waiting)
        case "Paused": self.init(label: "Paused", tone: .warning, icon: MousseIcons.paused)
        case "Done": self.init(label: "Done", tone: .success, icon: MousseIcons.done)
        case "Failed": self.init(label: "Failed", tone: .danger, icon: MousseIcons.failed)
        case let other?: self.init(label: other, tone: .neutral, icon: nil)
        case nil: return nil
        }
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
