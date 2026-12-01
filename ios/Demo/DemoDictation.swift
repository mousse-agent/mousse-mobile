import Foundation

/// Debug demo: dictation with no microphone or recognizer. It "hears" `sentence` a word at a time with a moving
/// level, then stays quiet until Done (the words so far) or Cancel (nothing), like a recognizer between sentences.
@MainActor final class DemoDictationSource: DictationSource {
    let permissions: DictationPermissions = []
    private let words: [String]
    private var onEvent: (@MainActor (DictationEvent) -> Void)?
    private var timer: Timer?
    private var tick = 0
    private var heard = 0
    private static let interval: TimeInterval = 0.09
    private static let ticksPerWord = 4

    init(sentence: String = "Can you check the release notes") {
        words = sentence.split(separator: " ").map(String.init)
    }

    private var text: String { words.prefix(heard).joined(separator: " ") }

    func start(_ onEvent: @escaping @MainActor (DictationEvent) -> Void) {
        stop()
        self.onEvent = onEvent
        tick = 0
        heard = 0
        timer = Timer.scheduledTimer(withTimeInterval: Self.interval, repeats: true) { [weak self] timer in
            guard let self else { return timer.invalidate() }
            Task { @MainActor in self.step() }
        }
    }

    private func step() {
        guard let onEvent else { return }
        tick += 1
        let speaking = heard < words.count
        onEvent(.level(speaking ? 0.35 + 0.55 * abs(sin(Float(tick) * 0.9)) : 0.04))
        if speaking, tick % Self.ticksPerWord == 0 {
            heard += 1
            onEvent(.partial(text))
        }
    }

    func finish() {
        guard let onEvent else { return }
        let words = text
        stop()
        onEvent(words.isEmpty ? .failed(.noSpeech) : .final(words))
        onEvent(.ended)
    }

    func cancel() {
        guard let onEvent else { return }
        stop()
        onEvent(.ended)
    }

    private func stop() {
        timer?.invalidate()
        timer = nil
        onEvent = nil
    }
}
