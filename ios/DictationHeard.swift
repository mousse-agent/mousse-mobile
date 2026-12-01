import Foundation

/// One result from the speech recognizer: its words, and where the first one starts in the audio once the recognizer
/// has timed them (nil while they are only a guess).
struct HeardResult: Equatable {
    let text: String
    let start: TimeInterval?
}

/// The words of one dictation, built from the recognizer's results. Plain Foundation, so
/// `scripts/check-dictation.swift` checks it on macOS.
///
/// On the device, iOS starts a fresh transcription after a pause: it sends the stretch it heard once more with its
/// words timed (`speechRecognitionMetadata` set, real segment timestamps), then only what is said next, untimed again.
/// So a timed result is kept as a stretch and untimed results are the current guess after it. A timed result that
/// starts where a kept stretch starts, or earlier, covers that audio again and replaces it: a revision, or the final
/// result of a recognizer that never started over. Text length is never used: a revision can be shorter.
struct HeardText: Equatable {
    private struct Stretch: Equatable {
        let start: TimeInterval
        let text: String
    }

    private var stretches: [Stretch] = []
    private var current = ""

    var text: String {
        (stretches.map(\.text) + [current])
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty }
            .joined(separator: " ")
    }

    mutating func add(_ result: HeardResult) {
        guard let start = result.start else {
            current = result.text
            return
        }
        stretches.removeAll { $0.start >= start }
        if !result.text.trimmingCharacters(in: .whitespaces).isEmpty {
            stretches.append(Stretch(start: start, text: result.text))
        }
        current = ""
    }
}
