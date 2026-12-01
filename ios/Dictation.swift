import AVFoundation
import Combine
import Speech
import SwiftUI
import UIKit

/// Why dictation stopped early. Fixed kinds, so every source reports the same few (AGENTS.md rule 4).
enum DictationError: Equatable {
    case permissionDenied, unavailable, noSpeech, network, busy, failed
}

/// What a `DictationSource` reports, always on the main actor. After `start` a source sends any number of `partial`
/// and `level`, then at most one `final` (the words heard, never lost to an error) and at most one `failed`, then
/// `ended` exactly once. After `cancel` it sends only `ended`.
enum DictationEvent: Equatable {
    /// Everything heard so far in this session; it may still change.
    case partial(String)
    /// The text to keep.
    case final(String)
    /// The microphone's loudness from 0 to 1.
    case level(Float)
    case failed(DictationError)
    case ended
}

/// What a source needs the person to allow before it starts.
struct DictationPermissions: OptionSet {
    let rawValue: Int
    static let microphone = DictationPermissions(rawValue: 1)
    /// Apple's speech recognition (SFSpeechRecognizer).
    static let speech = DictationPermissions(rawValue: 2)
}

/// Something that turns speech into text for the composer: today the phone's own recognizer (`OsDictationSource`).
/// A later source (a paired computer's speech model, docs/phone-controls.md) implements the same three calls and
/// events, so `Dictation` and the composer stay as they are.
@MainActor protocol DictationSource: AnyObject {
    /// What `Dictation` asks the person for the first time it starts.
    var permissions: DictationPermissions { get }
    /// Starts listening. Events go to `onEvent` until `.ended`.
    func start(_ onEvent: @escaping @MainActor (DictationEvent) -> Void)
    /// Stops listening and delivers the final text.
    func finish()
    /// Stops listening and drops what was heard.
    func cancel()
}

private struct DictationSourceKey: EnvironmentKey {
    static let defaultValue: @MainActor () -> DictationSource = { OsDictationSource() }
}

extension EnvironmentValues {
    /// Makes the dictation source for a composer. The debug demo provides a fake one.
    var dictationSource: @MainActor () -> DictationSource {
        get { self[DictationSourceKey.self] }
        set { self[DictationSourceKey.self] = newValue }
    }
}

/// A short plain line for the person.
func dictationMessage(_ error: DictationError, speech: Bool = false) -> String {
    switch error {
    case .permissionDenied:
        return speech ? "Speech recognition is off for Mousse. Allow it in Settings › Mousse."
            : "Microphone access is off for Mousse. Allow it in Settings › Mousse."
    case .unavailable: return "Dictation isn’t available on this iPhone. You can still type."
    case .noSpeech: return "Didn’t catch anything. Try again."
    case .network: return "Couldn’t reach speech recognition. Check the connection and try again."
    case .busy: return "The microphone is busy, maybe with a call. Try again in a moment."
    case .failed: return "Dictation stopped. Try again."
    }
}

/// The seconds listened and the wave's levels. They change ten times a second, so only the bar watches them.
@MainActor final class DictationMeter: ObservableObject {
    @Published fileprivate(set) var seconds = 0
    @Published fileprivate(set) var levels = Dictation.silence
}

/// A composer's dictation: idle or listening, the text heard so far (`partial`), the seconds listened and the last
/// `levelCount` loudness values (in `meter`), and a short plain `message` when it couldn't listen. The final text goes
/// to `onText`; typed text is never touched. It asks for the microphone (and speech recognition) the first time it
/// starts, stops keeping the text when the app goes to the background, and drops a session still running when it goes.
@MainActor final class Dictation: ObservableObject {
    /// The bars the wave shows: about 2.4 s at a tenth of a second each.
    static let levelCount = 24
    static let silence = [Float](repeating: 0, count: levelCount)
    private static let tick: TimeInterval = 0.1
    /// How long Done waits for the source's final text before keeping the last partial text instead.
    private static let finishWait: TimeInterval = 4

    @Published private(set) var listening = false
    /// Done was tapped and the final text is on its way.
    @Published private(set) var finishing = false
    @Published private(set) var partial = ""
    @Published private(set) var message: String?
    /// A permission is off; `openSettings()` takes the person there.
    @Published private(set) var settingsNeeded = false
    let meter = DictationMeter()

    /// Where the words come from; the phone's own recognizer when nil. Set it before starting, for example from
    /// `\.dictationSource`.
    var source: DictationSource?
    /// Gets the final text to put in the field.
    var onText: (String) -> Void

    private var session = 0
    private var peak: Float = 0
    private var started = Date()
    private var ticker: Timer?
    private var finishTimer: Timer?
    private var watching: Set<AnyCancellable> = []
    /// Stops a session still running when the composer that owns this goes away.
    private let lifetime = Lifetime()

    init(source: DictationSource? = nil, onText: @escaping (String) -> Void = { _ in }) {
        self.source = source
        self.onText = onText
        NotificationCenter.default.publisher(for: UIApplication.didEnterBackgroundNotification)
            .sink { [weak self] _ in self?.finish() }
            .store(in: &watching)
    }

    /// Starts listening, first asking for what the source needs if the person hasn't been asked yet.
    func start() {
        guard !listening else { return }
        dismissMessage()
        let source = self.source ?? OsDictationSource()
        self.source = source
        allow(source.permissions) { [weak self] refused in
            guard let self else { return }
            if let refused {
                self.message = refused
                self.settingsNeeded = true
            } else {
                self.begin(source)
            }
        }
    }

    /// Stops listening and keeps the text.
    func finish() {
        guard listening, !finishing, let source else { return }
        finishing = true
        source.finish()
        let mine = session
        finishTimer = Timer.scheduledTimer(withTimeInterval: Self.finishWait, repeats: false) { [weak self] _ in
            Task { @MainActor in
                // The source never answered: keep what it showed last.
                guard let self, mine == self.session, self.listening else { return }
                let text = self.partial
                self.end()
                self.source?.cancel()
                if !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { self.onText(text) }
            }
        }
    }

    /// Stops listening and drops what was heard.
    func cancel() {
        guard listening else { return }
        end()
        source?.cancel()
    }

    func dismissMessage() {
        message = nil
        settingsNeeded = false
    }

    /// Opens Mousse's page in Settings, where the microphone and speech recognition can be allowed.
    func openSettings() {
        if let url = URL(string: UIApplication.openSettingsURLString) { UIApplication.shared.open(url) }
    }

    /// Asks for each permission still undecided, in turn. `done` gets nil when all are allowed, else what to say.
    private func allow(_ needed: DictationPermissions, _ done: @escaping @MainActor (String?) -> Void) {
        let audio = AVAudioSession.sharedInstance()
        if needed.contains(.microphone) {
            switch audio.recordPermission {
            case .granted: break
            case .denied: return done(dictationMessage(.permissionDenied))
            default:
                audio.requestRecordPermission { granted in
                    Task { @MainActor [weak self] in
                        guard let self else { return }
                        if granted { self.allow(needed.subtracting(.microphone), done) }
                        else { done(dictationMessage(.permissionDenied)) }
                    }
                }
                return
            }
        }
        if needed.contains(.speech) {
            switch SFSpeechRecognizer.authorizationStatus() {
            case .authorized: break
            case .denied: return done(dictationMessage(.permissionDenied, speech: true))
            case .restricted: return done(dictationMessage(.unavailable))
            default:
                SFSpeechRecognizer.requestAuthorization { status in
                    Task { @MainActor [weak self] in
                        guard let self else { return }
                        if status == .authorized { self.allow(needed.subtracting(.speech), done) }
                        else { done(dictationMessage(status == .restricted ? .unavailable : .permissionDenied, speech: true)) }
                    }
                }
                return
            }
        }
        done(nil)
    }

    private func begin(_ source: DictationSource) {
        guard !listening else { return }
        session += 1
        let mine = session
        listening = true
        finishing = false
        partial = ""
        meter.seconds = 0
        meter.levels = Self.silence
        peak = 0
        started = Date()
        ticker = Timer.scheduledTimer(withTimeInterval: Self.tick, repeats: true) { [weak self] timer in
            guard let self else { return timer.invalidate() }
            Task { @MainActor in self.sample() }
        }
        lifetime.end = { Task { @MainActor in source.cancel() } }
        source.start { [weak self] event in
            guard let self, mine == self.session else { return }
            self.handle(event)
        }
    }

    private func sample() {
        guard listening else { return }
        meter.levels = Array(meter.levels.dropFirst()) + [peak]
        // Halve rather than drop, so a source that reports less often than a tick still draws a wave.
        peak *= 0.5
        let now = Int(Date().timeIntervalSince(started))
        if now != meter.seconds { meter.seconds = now }
    }

    private func handle(_ event: DictationEvent) {
        switch event {
        case .partial(let text): partial = text
        case .level(let level): peak = max(peak, min(1, max(0, level)))
        case .final(let text):
            let kept = text.trimmingCharacters(in: .whitespacesAndNewlines)
            if !kept.isEmpty { onText(kept) }
        case .failed(let error):
            message = dictationMessage(error)
            settingsNeeded = error == .permissionDenied
        case .ended: end()
        }
    }

    private func end() {
        session += 1
        ticker?.invalidate()
        ticker = nil
        finishTimer?.invalidate()
        finishTimer = nil
        listening = false
        finishing = false
        partial = ""
        meter.levels = Self.silence
    }
}

/// Runs `end` when its owner is freed, without touching the owner's main-actor state from a deinit.
private final class Lifetime {
    var end: (() -> Void)?
    deinit { end?() }
}

/// `ListeningBar` for a dictation. It watches the meter itself, so the composer doesn't redraw with the wave.
struct DictationListeningBar: View {
    @ObservedObject var dictation: Dictation
    @ObservedObject private var meter: DictationMeter

    init(dictation: Dictation) {
        self.dictation = dictation
        meter = dictation.meter
    }

    var body: some View {
        ListeningBar(seconds: meter.seconds, levels: meter.levels, finishing: dictation.finishing,
                     onCancel: dictation.cancel, onDone: dictation.finish)
    }
}
