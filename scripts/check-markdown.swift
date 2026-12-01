// The iOS Markdown rules, checked on macOS:
//   swiftc -parse-as-library ios/MarkdownParser.swift ios/CodeHighlight.swift scripts/check-markdown.swift -o /tmp/md && /tmp/md
// The same cases as android/app/src/test/java/work/mousse/mobile/MarkdownParserTest.kt.
import Foundation

@main
struct MarkdownCheck {
    static var failures = 0

    static func expect<T: Equatable>(_ input: String, _ actual: T, _ expected: T) {
        if actual != expected {
            failures += 1
            print("FAIL \(input.debugDescription)\n  got      \(actual)\n  expected \(expected)")
        }
    }

    static func main() {
        let blocks: [(String, [MdBlock])] = [
            ("One line\nsame paragraph\n\nNext", [.paragraph("One line\nsame paragraph"), .paragraph("Next")]),
            ("## Plan ##", [.heading(2, "Plan")]),
            ("```kotlin\nval x = 1\n\nval y = 2\n```\nafter", [.code(language: "kotlin", code: "val x = 1\n\nval y = 2"), .paragraph("after")]),
            ("Here:\n```sh\nnpm run build", [.paragraph("Here:"), .code(language: "sh", code: "npm run build")]),
            ("- one\n- two\n  continued\n  - nested", [
                .item(marker: "•", depth: 0, text: "one"), .item(marker: "•", depth: 0, text: "two continued"),
                .item(marker: "•", depth: 1, text: "nested"),
            ]),
            ("1. first\n2) second", [.item(marker: "1.", depth: 0, text: "first"), .item(marker: "2.", depth: 0, text: "second")]),
            ("> quoted\n> more", [.quote("quoted\nmore")]),
            ("| a | b |\n|---|:--:|\n| 1 | 2 |", [.table(header: ["a", "b"], rows: [["1", "2"]])]),
            ("text\n\n---\n\nmore", [.paragraph("text"), .rule, .paragraph("more")]),
            ("a | b without divider", [.paragraph("a | b without divider")]),
            // Image markup alone leaves no empty paragraph behind.
            ("![screenshot](shot.png)\n\nAfter", [.paragraph("After")]),
            // Task lists keep their state in the marker; an ordered item's brackets are its text.
            ("- [ ] todo\n- [x] done\n1. [ ] not a task", [
                .item(marker: "[ ]", depth: 0, text: "todo"), .item(marker: "[x]", depth: 0, text: "done"),
                .item(marker: "1.", depth: 0, text: "[ ] not a task"),
            ]),
            // Math shows as its source, in a block of its own, whether it spans lines or not.
            ("$$\na^2 + b^2\n$$\nafter", [.code(language: "math", code: "a^2 + b^2"), .paragraph("after")]),
            ("$$ e = mc^2 $$", [.code(language: "math", code: "e = mc^2")]),
        ]
        for (input, expected) in blocks { expect(input, parseMarkdown(input), expected) }

        let inline: [(String, String, [MdSpan])] = [
            ("run `npm test` now", "run npm test now", [MdSpan(start: 4, end: 12, style: .code)]),
            ("**bold** and *it*", "bold and it", [MdSpan(start: 0, end: 4, style: .bold), MdSpan(start: 9, end: 11, style: .italic)]),
            ("see [docs](https://x.y/z)", "see docs", [MdSpan(start: 4, end: 8, style: .link, url: "https://x.y/z")]),
            ("snake_case_name stays", "snake_case_name stays", []),
            ("2 * 3 * 4", "2 * 3 * 4", []),
            ("~~gone~~", "gone", [MdSpan(start: 0, end: 4, style: .strike)]),
            (#"a \*literal\*"#, "a *literal*", []),
            ("`unclosed", "`unclosed", []),
            ("See ![the shot](a.png) here", "See here", []),
            ("![x](a.png) then [docs](d)", "then docs", [MdSpan(start: 5, end: 9, style: .link, url: "d")]),
            // Bare links end before the sentence's punctuation and keep a bracket they opened.
            ("see https://x.y/z.", "see https://x.y/z.", [MdSpan(start: 4, end: 17, style: .link, url: "https://x.y/z")]),
            ("(https://a.b/c_(d))", "(https://a.b/c_(d))", [MdSpan(start: 1, end: 18, style: .link, url: "https://a.b/c_(d)")]),
            ("a https:// b and xhttps://a.b", "a https:// b and xhttps://a.b", []),
            // Mousse addresses: bare, in <...>, or a link's target; the address in a link's own words is not a second link.
            ("open mousse://thread/t-1.", "open mousse://thread/t-1.", [MdSpan(start: 5, end: 24, style: .link, url: "mousse://thread/t-1")]),
            ("<mousse://bot/b-1> hi", "mousse://bot/b-1 hi", [MdSpan(start: 0, end: 16, style: .link, url: "mousse://bot/b-1")]),
            ("[Pair fix](mousse://thread/t-1)", "Pair fix", [MdSpan(start: 0, end: 8, style: .link, url: "mousse://thread/t-1")]),
            ("[mousse://thread/t-1](mousse://thread/t-1)", "mousse://thread/t-1", [MdSpan(start: 0, end: 19, style: .link, url: "mousse://thread/t-1")]),
            ("`mousse://thread/t-1`", "mousse://thread/t-1", [MdSpan(start: 0, end: 19, style: .code)]),
            ("xmousse://thread/t-1 and mousse://thread/t-\u{fc} and mousse://", "xmousse://thread/t-1 and mousse://thread/t-\u{fc} and mousse://", []),
            // A pairing link counts only as a Markdown link, where someone chose to make it one.
            ("a mousse://pair#T1 or <mousse://pair#T1>", "a mousse://pair#T1 or <mousse://pair#T1>", []),
            ("[Pair](mousse://pair#T1)", "Pair", [MdSpan(start: 0, end: 4, style: .link, url: "mousse://pair#T1")]),
            ("(mousse://thread/t-1)s", "(mousse://thread/t-1)s", [MdSpan(start: 1, end: 20, style: .link, url: "mousse://thread/t-1")]),
            ("a_mousse://thread/t-1", "a_mousse://thread/t-1", []),
        ]
        for (input, text, spans) in inline {
            let parsed = parseInline(input)
            expect(input, parsed.text, text)
            expect(input, parsed.spans, spans)
        }

        let k = CodeKind.keyword
        let code: [(String, String, [CodeSpan])] = [
            ("kotlin", "val x = 1 // one", [
                CodeSpan(start: 0, end: 3, kind: k), CodeSpan(start: 8, end: 9, kind: .number), CodeSpan(start: 10, end: 16, kind: .comment),
            ]),
            ("python", "def f(a):\n    return \"s\"  # c", [
                CodeSpan(start: 0, end: 3, kind: k), CodeSpan(start: 4, end: 5, kind: .function), CodeSpan(start: 14, end: 20, kind: k),
                CodeSpan(start: 21, end: 24, kind: .str), CodeSpan(start: 26, end: 29, kind: .comment),
            ]),
            // A JSON key is coloured apart from a value.
            ("json", "{\"a\": 1, \"b\": true}", [
                CodeSpan(start: 1, end: 4, kind: .function), CodeSpan(start: 6, end: 7, kind: .number),
                CodeSpan(start: 9, end: 12, kind: .function), CodeSpan(start: 14, end: 18, kind: k),
            ]),
            ("sql", "SELECT id FROM t -- c", [
                CodeSpan(start: 0, end: 6, kind: k), CodeSpan(start: 10, end: 14, kind: k), CodeSpan(start: 17, end: 21, kind: .comment),
            ]),
            ("swift", "let s = Text(\"a\\\"b\")", [
                CodeSpan(start: 0, end: 3, kind: k), CodeSpan(start: 8, end: 12, kind: .function), CodeSpan(start: 13, end: 19, kind: .str),
            ]),
            // No grammar, and blocks too large to colour, stay plain.
            ("", "val x = 1", []),
            ("kotlin", String(repeating: "val x = 1\n", count: maxHighlightLines), []),
        ]
        for (language, source, spans) in code { expect("\(language): \(source)", highlightCode(language, source), spans) }

        if failures > 0 {
            print("\(failures) Markdown checks failed")
            exit(1)
        }
        print("\(blocks.count + inline.count + code.count) Markdown checks passed")
    }
}
