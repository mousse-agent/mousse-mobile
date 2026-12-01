// The iOS icon map rules, checked on macOS from the repo root:
//   swiftc -parse-as-library ios/MousseUI/Sources/MousseUI/MousseIconRules.swift \
//     ios/MousseUI/Sources/MousseUI/MousseIconKeys.swift scripts/check-icons.swift -o build/check-icons && build/check-icons
// The same cases as android/app/src/test/java/work/mousse/mobile/IconMapTest.kt, from design/mobile-icon-map.json.
import Foundation

@main
struct IconCheck {
    static func mismatches(_ cases: [String: [[String]]]) -> [String] {
        var found: [String] = []
        for row in cases["providers"] ?? [] where MousseIconKeys.providerKey(row[0]) != row[1] {
            found.append("provider \(row[0].debugDescription): \(MousseIconKeys.providerKey(row[0])), want \(row[1])")
        }
        for row in cases["marks"] ?? [] {
            let got = MousseIconKeys.markKey(provider: row[0]) ?? "provider"
            if got != row[1] { found.append("mark \(row[0].debugDescription): \(got), want \(row[1])") }
        }
        for row in cases["models"] ?? [] {
            let got = MousseIconKeys.modelBrand(row[0], label: row[1], provider: row[2])
            if got != row[3] { found.append("model \(row[0].debugDescription): \(got), want \(row[3])") }
        }
        for row in cases["files"] ?? [] where MousseIconKeys.fileIconName(row[0]) != row[1] {
            found.append("file \(row[0].debugDescription): \(MousseIconKeys.fileIconName(row[0])), want \(row[1])")
        }
        return found
    }

    static func main() {
        guard let data = FileManager.default.contents(atPath: "design/mobile-icon-map.json"),
              let map = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let raw = map["cases"] as? [String: Any] else {
            print("FAIL can't read design/mobile-icon-map.json (run from the repo root)")
            exit(1)
        }
        var cases: [String: [[String]]] = [:]
        for (name, value) in raw where !name.hasPrefix("_") { cases[name] = value as? [[String]] ?? [] }
        var failures = mismatches(cases)
        if (cases["providers"]?.count ?? 0) < 40 { failures.append("too few provider cases") }
        // The must-fail control: a brand's name inside a custom ACP entry is not that brand, and a .kt file is code.
        let wrong = mismatches(["providers": [["acp:openai-helper", "openai"]], "files": [["Main.kt", "fileText"]]])
        if wrong.count != 2 { failures.append("the check accepted wrong cases: \(wrong)") }
        // A thread with no provider shows its model's maker; a provider decides when there is one.
        if MousseIconKeys.markKey(provider: nil, model: "claude-opus-5-5") != "anthropic" { failures.append("no model fallback") }
        if MousseIconKeys.markKey(provider: "pi:local-ollama", model: "llama-4") != nil { failures.append("a local server borrowed a brand") }
        for failure in failures { print("FAIL \(failure)") }
        if !failures.isEmpty { exit(1) }
        print("Icon map: \(cases.values.map(\.count).reduce(0, +)) cases hold")
    }
}
