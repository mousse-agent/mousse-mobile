package work.mousse.mobile

import uniffi.mousse_mobile_core.CallFailureKind
import uniffi.mousse_mobile_core.ComputerStatusKind

// Words, tones and icons for the core's states, shared by the home, the thread and the settings screens.

/** The core's activity words, shown with desktop's status marks. */
internal fun threadStatus(activity: String?): ThreadStatus? = when (activity) {
    "Working" -> ThreadStatus("Working", Tone.Running, null)
    "Input" -> ThreadStatus("Needs you", Tone.NeedsYou, MousseIcons.needsInput)
    "Waiting" -> ThreadStatus("Waiting", Tone.Neutral, MousseIcons.waiting)
    "Paused" -> ThreadStatus("Paused", Tone.Warning, MousseIcons.paused)
    "Done" -> ThreadStatus("Done", Tone.Success, MousseIcons.done)
    "Failed" -> ThreadStatus("Failed", Tone.Danger, MousseIcons.failed)
    null -> null
    else -> ThreadStatus(activity, Tone.Neutral, null)
}

internal val ComputerStatusKind.label: String get() = when (this) {
    ComputerStatusKind.ONLINE -> "Connected"
    ComputerStatusKind.CONNECTING -> "Connecting"
    ComputerStatusKind.OFFLINE -> "Offline"
    // Refused at the connection: the computer removed this phone's pairing.
    ComputerStatusKind.ACCESS_DENIED -> "No longer accepts this phone"
    ComputerStatusKind.UPDATE_NEEDED -> "Update needed"
}

internal val ComputerStatusKind.tone: Tone get() = when (this) {
    ComputerStatusKind.ONLINE -> Tone.Success
    ComputerStatusKind.CONNECTING -> Tone.Warning
    ComputerStatusKind.OFFLINE -> Tone.Neutral
    ComputerStatusKind.ACCESS_DENIED, ComputerStatusKind.UPDATE_NEEDED -> Tone.Danger
}

internal val CallFailureKind.label: String get() = when (this) {
    CallFailureKind.CONNECTING -> "Connecting"
    CallFailureKind.OFFLINE -> "Offline"
    CallFailureKind.BUSY -> "Busy"
    CallFailureKind.DID_NOT_ANSWER -> "Didn’t answer"
    CallFailureKind.ACCESS_DENIED -> "Access denied"
    CallFailureKind.UPDATE_NEEDED -> "Update needed"
    CallFailureKind.MAY_HAVE_HAPPENED -> "May have happened"
}

internal val CallFailureKind.tone: Tone get() = when (this) {
    CallFailureKind.CONNECTING, CallFailureKind.BUSY -> Tone.Warning
    CallFailureKind.OFFLINE, CallFailureKind.DID_NOT_ANSWER -> Tone.Neutral
    else -> Tone.Danger
}

internal val CallFailureKind.icon: MousseIcon get() = when (this) {
    CallFailureKind.ACCESS_DENIED -> MousseIcons.lock
    CallFailureKind.UPDATE_NEEDED -> MousseIcons.refresh
    CallFailureKind.OFFLINE, CallFailureKind.DID_NOT_ANSWER, CallFailureKind.CONNECTING -> MousseIcons.offline
    else -> MousseIcons.alert
}
