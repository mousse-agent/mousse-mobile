import AVFoundation
import Foundation
import Speech

/// The fixed kind for an error from Apple's speech recognition or the audio session.
func dictationError(domain: String, code: Int) -> DictationError {
    switch (domain, code) {
    case (NSURLErrorDomain, _): return .network
    // "No speech detected", and the retry the server asks for after silence.
    case ("kAFAssistantErrorDomain", 1110), ("kAFAssistantErrorDomain", 203): return .noSpeech
    // Siri and Dictation turned off, no recognizer assets on the device, or none could start.
    case ("kLSRErrorDomain", 201), ("kLSRErrorDomain", 102), ("kLSRErrorDomain", 300): return .unavailable
    // The server-based recognizer lost its connection.
    case ("kAFAssistantErrorDomain", 1107), ("kAFAssistantErrorDomain", 1108), ("kAFAssistantErrorDomain", 1100): return .network
    case (NSOSStatusErrorDomain, Int(AVAudioSession.ErrorCode.isBusy.rawValue)),
         (NSOSStatusErrorDomain, Int(AVAudioSession.ErrorCode.insufficientPriority.rawValue)),
         (NSOSStatusErrorDomain, Int(AVAudioSession.ErrorCode.cannotStartRecording.rawValue)): return .busy
    default: return .failed
    }
}

/// Whether a new result starts over instead of revising the last one. After a pause some iOS versions begin a fresh
/// transcription with only the words said since; the earlier words are then kept by the source.
func dictationRestarted(previous: String, now: String) -> Bool {
    let before = previous.lowercased()
    let after = now.lowercased()
    guard !before.isEmpty, !after.isEmpty, after.count < before.count, !before.hasPrefix(after) else { return false }
    // A revision keeps the opening word; a fresh transcription rarely starts with the same one, and is much shorter.
    let firstBefore = before.split(separator: " ").first
    let firstAfter = after.split(separator: " ").first
    return firstBefore != firstAfter || after.count * 2 <= before.count
}

private func join(_ a: String, _ b: String) -> String {
    [a, b].map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }.joined(separator: " ")
}

/// Dictation with the iPhone's own speech recognizer: SFSpeechRecognizer on the microphone's buffers from
/// AVAudioEngine, on the device when it supports it, with partial results. The audio session is active only while
/// listening. Neither the audio nor the text is logged.
@MainActor final class OsDictationSource: DictationSource {
    let permissions: DictationPermissions = [.microphone, .speech]
    private let engine = AVAudioEngine()
    private var recognizer: SFSpeechRecognizer?
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var task: SFSpeechRecognitionTask?
    private var onEvent: (@MainActor (DictationEvent) -> Void)?
    private var session = 0
    /// Text from before the recognizer started a fresh transcription.
    private var kept = ""
    /// The latest transcription.
    private var last = ""
    private var finishing = false
    private var tapped = false
    private var interruption: NSObjectProtocol?

    func start(_ onEvent: @escaping @MainActor (DictationEvent) -> Void) {
        close()
        session += 1
        let mine = session
        self.onEvent = onEvent
        kept = ""
        last = ""
        finishing = false
        guard let recognizer = SFSpeechRecognizer() else { return stop(text: nil, error: .unavailable) }
        // Off line with no recognizer on the device for this language.
        guard recognizer.isAvailable else {
            return stop(text: nil, error: recognizer.supportsOnDeviceRecognition ? .unavailable : .network)
        }
        let request = SFSpeechAudioBufferRecognitionRequest()
        request.shouldReportPartialResults = true
        request.taskHint = .dictation
        if recognizer.supportsOnDeviceRecognition { request.requiresOnDeviceRecognition = true }
        if #available(iOS 16, *) { request.addsPunctuation = true }
        self.recognizer = recognizer

        let audio = AVAudioSession.sharedInstance()
        do {
            try audio.setCategory(.record, mode: .measurement, options: .duckOthers)
            try audio.setActive(true, options: .notifyOthersOnDeactivation)
        } catch {
            return stop(text: nil, error: dictationError(domain: (error as NSError).domain, code: (error as NSError).code))
        }
        let input = engine.inputNode
        let format = input.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0 else { return stop(text: nil, error: .unavailable) }
        input.installTap(onBus: 0, bufferSize: 1024, format: format, block: Self.tap(request) { [weak self] level in
            guard let self, mine == self.session else { return }
            self.onEvent?(.level(level))
        })
        tapped = true
        engine.prepare()
        do {
            try engine.start()
        } catch {
            return stop(text: nil, error: .busy)
        }
        self.request = request
        task = recognizer.recognitionTask(with: request, resultHandler: Self.results { [weak self] text, isFinal, error in
            guard let self, mine == self.session else { return }
            self.heard(text, isFinal: isFinal, error: error)
        })
        // A call or another app taking the microphone ends the session, keeping what was heard.
        interruption = NotificationCenter.default.addObserver(
            forName: AVAudioSession.interruptionNotification, object: audio, queue: .main
        ) { [weak self] note in
            let began = (note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt) == AVAudioSession.InterruptionType.began.rawValue
            if began { Task { @MainActor in self?.finish() } }
        }
    }

    func finish() {
        guard onEvent != nil, !finishing else { return }
        finishing = true
        stopAudio()
        // The recognizer answers with a final result, or an error when it heard nothing.
        request?.endAudio()
    }

    func cancel() {
        guard let onEvent else { return }
        close()
        onEvent(.ended)
    }

    private func heard(_ text: String?, isFinal: Bool, error: NSError?) {
        if let text {
            if dictationRestarted(previous: last, now: text) { kept = join(kept, last) }
            last = text
        }
        let words = join(kept, last)
        if isFinal { return stop(text: words, error: nil) }
        if let error {
            let kind = dictationError(domain: error.domain, code: error.code)
            if words.isEmpty { return stop(text: nil, error: finishing ? .noSpeech : kind) }
            // Words were heard: keep them; say why only when it stopped before Done.
            return stop(text: words, error: finishing || kind == .noSpeech ? nil : kind)
        }
        if text != nil { onEvent?(.partial(words)) }
    }

    private func stop(text: String?, error: DictationError?) {
        guard let onEvent else { return }
        close()
        if let text, !text.isEmpty { onEvent(.final(text)) }
        if let error { onEvent(.failed(error)) }
        onEvent(.ended)
    }

    private func stopAudio() {
        if engine.isRunning { engine.stop() }
        if tapped {
            engine.inputNode.removeTap(onBus: 0)
            tapped = false
        }
    }

    private func close() {
        session += 1
        stopAudio()
        request?.endAudio()
        request = nil
        task?.cancel()
        task = nil
        recognizer = nil
        if let interruption { NotificationCenter.default.removeObserver(interruption) }
        interruption = nil
        onEvent = nil
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }

    /// The microphone's tap, made outside the main actor because it runs on the audio thread: it feeds the request
    /// and reports the buffer's loudness on the main actor.
    private nonisolated static func tap(
        _ request: SFSpeechAudioBufferRecognitionRequest, level: @escaping @MainActor (Float) -> Void
    ) -> AVAudioNodeTapBlock {
        { buffer, _ in
            request.append(buffer)
            let loudness = Self.loudness(buffer)
            Task { @MainActor in level(loudness) }
        }
    }

    /// The recognizer's handler, made outside the main actor; the results go to the main actor.
    private nonisolated static func results(
        _ heard: @escaping @MainActor (String?, Bool, NSError?) -> Void
    ) -> (SFSpeechRecognitionResult?, Error?) -> Void {
        { result, error in
            let text = result?.bestTranscription.formattedString
            let isFinal = result?.isFinal ?? false
            let failure = error.map { $0 as NSError }
            Task { @MainActor in heard(text, isFinal, failure) }
        }
    }

    /// The buffer's RMS as 0 to 1: -50 dB and below is silence, -10 dB a loud voice.
    private nonisolated static func loudness(_ buffer: AVAudioPCMBuffer) -> Float {
        guard let samples = buffer.floatChannelData?[0], buffer.frameLength > 0 else { return 0 }
        let count = Int(buffer.frameLength)
        var sum: Float = 0
        for index in 0..<count { sum += samples[index] * samples[index] }
        let decibels = 20 * log10(max(sqrt(sum / Float(count)), 1e-7))
        return min(1, max(0, (decibels + 50) / 40))
    }
}
