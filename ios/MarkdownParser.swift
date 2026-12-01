import Foundation

/// Markdown blocks the phone draws; the same rules as Android's MarkdownParser.kt (its tests list the cases). A task
/// item's marker is `[ ]` or `[x]`; a `$$` block is code in the language `math`, shown as its source.
enum MdBlock: Equatable {
    case paragraph(String)
    case heading(Int, String)
    case item(marker: String, depth: Int, text: String)
    case code(language: String, code: String)
    case quote(String)
    case table(header: [String], rows: [[String]])
    case rule
}

enum MdStyle { case bold, italic, code, strike, link }

struct MdSpan: Equatable {
    let start: Int
    let end: Int
    let style: MdStyle
    var url: String? = nil
}

private func match(_ pattern: String, _ text: String) -> [String]? {
    guard let regex = try? NSRegularExpression(pattern: pattern),
          let found = regex.firstMatch(in: text, range: NSRange(text.startIndex..., in: text)) else { return nil }
    return (0..<found.numberOfRanges).map { index in
        Range(found.range(at: index), in: text).map { String(text[$0]) } ?? ""
    }
}

private let fencePattern = #"^\s{0,3}(```+|~~~+)\s*([\w+#.-]*).*$"#
private let headingPattern = #"^\s{0,3}(#{1,6})\s+(.*?)\s*#*\s*$"#
private let itemPattern = #"^(\s*)([-*+]|\d{1,3}[.)])\s+(.*)$"#
private let rulePattern = #"^\s{0,3}([-*_])(\s*\1){2,}\s*$"#
private let dividerPattern = #"^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$"#
private let taskPattern = #"^\[([ xX])\]\s+(.*)$"#

private func trimEnd(_ text: String) -> String {
    var end = text.endIndex
    while end > text.startIndex, text[text.index(before: end)].isWhitespace { end = text.index(before: end) }
    return String(text[..<end])
}

func parseMarkdown(_ source: String) -> [MdBlock] {
    let lines = source.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n")
    var blocks: [MdBlock] = []
    var paragraph = ""
    func flush() {
        // A paragraph of nothing but image markup is left out: the phone shows a message's pictures as thumbnails.
        let trimmed = paragraph.trimmingCharacters(in: .whitespacesAndNewlines)
        if !parseInline(trimmed).text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { blocks.append(.paragraph(trimmed)) }
        paragraph = ""
    }
    var i = 0
    while i < lines.count {
        let line = lines[i]
        if let open = match(fencePattern, line) {
            flush()
            let marker = open[1]
            var code = ""
            i += 1
            while i < lines.count && !lines[i].trimmingCharacters(in: .whitespaces).hasPrefix(marker) {
                // Joined as Kotlin joins it: blank lines before the first text are dropped.
                if !code.isEmpty { code += "\n" }
                code += lines[i]
                i += 1
            }
            blocks.append(.code(language: open[2], code: code))
            i += 1
            continue
        }
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        if trimmed.hasPrefix("$$") {
            flush()
            let first = String(trimmed.dropFirst(2))
            if trimEnd(first).hasSuffix("$$"), !first.trimmingCharacters(in: .whitespaces).isEmpty {
                blocks.append(.code(language: "math", code: String(trimEnd(first).dropLast(2)).trimmingCharacters(in: .whitespaces)))
                i += 1
                continue
            }
            var math = first.trimmingCharacters(in: .whitespaces)
            i += 1
            while i < lines.count, !lines[i].trimmingCharacters(in: .whitespaces).hasPrefix("$$") {
                if !math.isEmpty { math += "\n" }
                math += lines[i]
                i += 1
            }
            blocks.append(.code(language: "math", code: math))
            i += 1
            continue
        }
        if trimmed.isEmpty { flush(); i += 1; continue }
        if let head = match(headingPattern, line) {
            flush()
            blocks.append(.heading(head[1].count, head[2]))
            i += 1
            continue
        }
        if match(rulePattern, line) != nil { flush(); blocks.append(.rule); i += 1; continue }
        if line.drop(while: { $0 == " " }).hasPrefix(">") {
            flush()
            var quote: [String] = []
            while i < lines.count, lines[i].drop(while: { $0 == " " }).hasPrefix(">") {
                var text = String(lines[i].drop(while: { $0 == " " }).dropFirst())
                if text.hasPrefix(" ") { text.removeFirst() }
                quote.append(text)
                i += 1
            }
            blocks.append(.quote(quote.joined(separator: "\n")))
            continue
        }
        if line.contains("|"), i + 1 < lines.count, match(dividerPattern, lines[i + 1]) != nil {
            flush()
            let header = cells(line)
            var rows: [[String]] = []
            i += 2
            while i < lines.count, lines[i].contains("|"), !lines[i].trimmingCharacters(in: .whitespaces).isEmpty {
                rows.append(cells(lines[i]))
                i += 1
            }
            blocks.append(.table(header: header, rows: rows))
            continue
        }
        if let bullet = match(itemPattern, line) {
            flush()
            let raw = bullet[2]
            let numbered = raw.first?.isNumber == true
            // Only bullets can be tasks: an ordered item's brackets are its text.
            let checked = numbered ? nil : match(taskPattern, bullet[3])
            let marker: String
            if let checked = checked { marker = checked[1] == " " ? "[ ]" : "[x]" }
            else if numbered { marker = String(raw.dropLast()) + "." }
            else { marker = "•" }
            var text = checked?[2] ?? bullet[3]
            i += 1
            while i < lines.count, !lines[i].trimmingCharacters(in: .whitespaces).isEmpty,
                  match(itemPattern, lines[i]) == nil, match(fencePattern, lines[i]) == nil, lines[i].hasPrefix("  ") {
                text += " " + lines[i].trimmingCharacters(in: .whitespaces)
                i += 1
            }
            blocks.append(.item(marker: marker, depth: bullet[1].replacingOccurrences(of: "\t", with: "    ").count / 2, text: text))
            continue
        }
        if !paragraph.isEmpty { paragraph += "\n" }
        paragraph += line.replacingOccurrences(of: #"\s+$"#, with: "", options: .regularExpression)
        i += 1
    }
    flush()
    return blocks
}

private func cells(_ line: String) -> [String] {
    var text = line.trimmingCharacters(in: .whitespaces)
    if text.hasPrefix("|") { text.removeFirst() }
    if text.hasSuffix("|") { text.removeLast() }
    return text.components(separatedBy: "|").map { $0.trimmingCharacters(in: .whitespaces) }
}

/// Inline styles over Characters: `code`, **bold**, *italic* / _italic_, ~~strike~~, [links](url), bare http(s) links,
/// and bare or `<…>` `mousse://` addresses (which the core checks before they show as a link, MessageLinks.swift).
func parseInline(_ source: String) -> (text: String, spans: [MdSpan]) {
    var out: [Character] = []
    var spans: [MdSpan] = []
    func boundary(_ text: [Character], _ index: Int) -> Bool {
        index < 0 || index >= text.count || !(text[index].isLetter || text[index].isNumber)
    }
    func find(_ text: [Character], _ mark: [Character], from: Int) -> Int? {
        guard from <= text.count - mark.count else { return nil }
        for i in from...(text.count - mark.count) where Array(text[i..<i + mark.count]) == mark { return i }
        return nil
    }
    func starts(_ text: [Character], _ mark: String, _ at: Int) -> Bool {
        let m = Array(mark)
        return at + m.count <= text.count && Array(text[at..<at + m.count]) == m
    }
    func scan(_ text: [Character], inLink: Bool = false) {
        var i = 0
        while i < text.count {
            let c = text[i]
            if c == "\\", i + 1 < text.count, "\\`*_~[]()#>!-".contains(text[i + 1]) {
                out.append(text[i + 1]); i += 2; continue
            }
            if c == "`", let end = find(text, ["`"], from: i + 1), end > i + 1 {
                let start = out.count
                out.append(contentsOf: text[(i + 1)..<end])
                spans.append(MdSpan(start: start, end: out.count, style: .code))
                i = end + 1
                continue
            }
            if c == "!", i + 1 < text.count, text[i + 1] == "[",
               let close = find(text, ["]", "("], from: i + 2), let end = find(text, [")"], from: close + 2) {
                // Image markup: the phone cannot fetch it, so it is dropped with one of the spaces around it.
                i = end + 1
                if i < text.count, text[i] == " ", out.last == nil || out.last == " " { i += 1 }
                continue
            }
            if c == "h", boundary(text, i - 1), starts(text, "https://", i) || starts(text, "http://", i) {
                var end = i
                while end < text.count, !text[end].isWhitespace, text[end] != "<" { end += 1 }
                // Trailing punctuation ends the sentence, not the link; a closing bracket stays when the link opened it.
                while end > i {
                    let last = text[end - 1]
                    let url = text[i..<end]
                    if ".,;:!?'\"".contains(last) ||
                        (last == ")" && url.filter({ $0 == "(" }).count < url.filter({ $0 == ")" }).count) {
                        end -= 1
                    } else {
                        break
                    }
                }
                // Something must follow the `//`.
                let scheme = starts(text, "https://", i) ? 8 : 7
                if end - i > scheme {
                    let url = String(text[i..<end])
                    let start = out.count
                    out.append(contentsOf: text[i..<end])
                    spans.append(MdSpan(start: start, end: out.count, style: .link, url: url))
                    i = end
                    continue
                }
            }
            if (c == "m" || c == "M"), !inLink, boundary(text, i - 1) {
                let end = bareMousseEnd(text, i)
                if end > i {
                    let start = out.count
                    out.append(contentsOf: text[i..<end])
                    spans.append(MdSpan(start: start, end: out.count, style: .link, url: String(text[i..<end])))
                    i = end
                    continue
                }
            }
            if c == "<", !inLink {
                let end = bareMousseEnd(text, i + 1)
                if end > i + 1, end < text.count, text[end] == ">" {
                    let start = out.count
                    out.append(contentsOf: text[(i + 1)..<end])
                    spans.append(MdSpan(start: start, end: out.count, style: .link, url: String(text[(i + 1)..<end])))
                    i = end + 1
                    continue
                }
            }
            if c == "[", let close = find(text, ["]", "("], from: i + 1), let end = find(text, [")"], from: close + 2) {
                let start = out.count
                scan(Array(text[(i + 1)..<close]), inLink: true)
                let url = String(text[(close + 2)..<end]).trimmingCharacters(in: .whitespaces)
                spans.append(MdSpan(start: start, end: out.count, style: .link, url: url))
                i = end + 1
                continue
            }
            var pair: (String, MdStyle)?
            if starts(text, "**", i) { pair = ("**", .bold) }
            else if starts(text, "__", i) && boundary(text, i - 1) { pair = ("__", .bold) }
            else if starts(text, "~~", i) { pair = ("~~", .strike) }
            else if c == "*", i + 1 < text.count, !text[i + 1].isWhitespace { pair = ("*", .italic) }
            else if c == "_", boundary(text, i - 1), i + 1 < text.count, !text[i + 1].isWhitespace { pair = ("_", .italic) }
            if let (mark, style) = pair {
                let m = Array(mark)
                var end = find(text, m, from: i + m.count)
                while let e = end, mark == "_", !boundary(text, e + 1) { end = find(text, m, from: e + 1) }
                if let e = end, e > i + m.count, !text[e - 1].isWhitespace {
                    let start = out.count
                    scan(Array(text[(i + m.count)..<e]), inLink: inLink)
                    spans.append(MdSpan(start: start, end: out.count, style: style))
                    i = e + m.count
                    continue
                }
            }
            out.append(c)
            i += 1
        }
    }
    scan(Array(source))
    return (String(out), spans.sorted { $0.start < $1.start })
}

let mousseScheme = "mousse://"

/// Where a bare `mousse://` address that starts at `start` ends, with the core's rule (`core/src/links.rs`,
/// `address_end`): the run of characters an address may hold, without the punctuation that ends a sentence. `start` when
/// none starts there, or when a letter outside ASCII cuts it short (`mousse://thread/t-ü`), which makes it other text.
func mousseAddressEnd(_ text: [Character], _ start: Int) -> Int {
    let scheme = Array(mousseScheme)
    guard start >= 0, start + scheme.count <= text.count,
          zip(text[start..<start + scheme.count], scheme).allSatisfy({ $0.lowercased() == String($1) }) else { return start }
    var end = start
    let limit = min(text.count, start + 4097)
    while end < limit, let ascii = text[end].asciiValue, (0x21...0x7e).contains(ascii), !"<>[]`\"'()".contains(text[end]) {
        end += 1
    }
    if end - start > 4096 { return start }
    while end > start + scheme.count, ".,;:!?)*~".contains(text[end - 1]) { end -= 1 }
    if end < text.count, text[end].isLetter || text[end].isNumber { return start }
    return end > start + scheme.count ? end : start
}

/// Where a bare or `<…>` Mousse address that starts at `start` ends, `start` when there is none. As in the core
/// (`message_links`), only a thread or bot address counts outside a Markdown link: a pairing link or another kind shows
/// as a link only where someone wrote it as one.
func bareMousseEnd(_ text: [Character], _ start: Int) -> Int {
    // As the core, an address starts a word: not after a letter, a digit or `_`.
    if start > 0, start <= text.count, text[start - 1] == "_" { return start }
    let host = start + mousseScheme.count
    func names(_ word: String) -> Bool {
        let w = Array(word)
        return host >= 0 && host + w.count <= text.count
            && zip(text[host..<host + w.count], w).allSatisfy { $0.lowercased() == String($1) }
    }
    return names("thread/") || names("bot/") ? mousseAddressEnd(text, start) : start
}
