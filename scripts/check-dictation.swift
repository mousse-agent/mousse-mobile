// The iOS dictation rule for joining the recognizer's results (ios/DictationHeard.swift), checked on macOS:
//   swiftc -parse-as-library ios/DictationHeard.swift scripts/check-dictation.swift -o /tmp/dictation && /tmp/dictation
import Foundation

@main
struct DictationCheck {
    /// The results in order, as iOS sends them (start nil: an untimed partial), and the text the person should get.
    static let cases: [(name: String, results: [HeardResult], expected: String)] = [
        ("a correction of the first word that makes the text shorter is a revision", [
            HeardResult(text: "Hey can you check", start: nil), HeardResult(text: "Hi can you check", start: nil),
        ], "Hi can you check"),
        ("a timed result that starts where a kept stretch starts revises it", [
            HeardResult(text: "Hey can you check", start: 0.4), HeardResult(text: "Hi can you check", start: 0.4),
        ], "Hi can you check"),
        ("a short stretch, then a pause and a longer one, keeps the first", [
            HeardResult(text: "Yes.", start: nil), HeardResult(text: "Yes.", start: 0.4),
            HeardResult(text: "Absolutely", start: nil), HeardResult(text: "Absolutely go ahead", start: nil),
        ], "Yes. Absolutely go ahead"),
        ("a stretch, then a pause and a new sentence", [
            HeardResult(text: "Thanks.", start: nil), HeardResult(text: "Thanks.", start: 0.3),
            HeardResult(text: "Could you", start: nil), HeardResult(text: "Could you check", start: nil),
        ], "Thanks. Could you check"),
        ("a pause before Done leaves an empty final result", [
            HeardResult(text: "Can you", start: nil), HeardResult(text: "Can you", start: 1.95),
            HeardResult(text: "Hear this", start: nil), HeardResult(text: "Hear this", start: 6.03),
            HeardResult(text: "", start: nil),
        ], "Can you Hear this"),
        ("a recognizer that never starts over times the whole session once", [
            HeardResult(text: "Can you", start: nil), HeardResult(text: "Can you hear this", start: nil),
            HeardResult(text: "Can you hear this", start: 1.95),
        ], "Can you hear this"),
    ]

    /// The names of the cases a rule gets wrong.
    static func wrong(_ rule: ([HeardResult]) -> String) -> [String] {
        cases.filter { rule($0.results) != $0.expected }.map(\.name)
    }

    static func main() {
        var failures = 0
        let heard = wrong { results in
            var text = HeardText()
            results.forEach { text.add($0) }
            return text.text
        }
        for name in heard { print("FAIL \(name)") }
        failures += heard.count

        // Must-fail controls: the same table rejects the rules it replaces. Keeping only the latest result (Apple's
        // sample) loses the words before a pause; guessing a fresh transcription from shorter text repeats a
        // corrected first word.
        let latest = wrong { $0.last?.text ?? "" }
        let shorter = wrong { results in
            var kept = "", last = ""
            for result in results where !result.text.isEmpty {
                if result.text.count < last.count { kept = [kept, last].filter { !$0.isEmpty }.joined(separator: " ") }
                last = result.text
            }
            return [kept, last].filter { !$0.isEmpty }.joined(separator: " ")
        }
        for (control, caught) in [("latest result only", latest), ("shorter text starts over", shorter)] where caught.isEmpty {
            print("FAIL control \"\(control)\" passed the table, so the table proves nothing")
            failures += 1
        }

        if failures > 0 {
            print("\(failures) dictation checks failed")
            exit(1)
        }
        print("Dictation rule: \(cases.count) cases pass; controls caught \(latest.count) and \(shorter.count)")
    }
}
