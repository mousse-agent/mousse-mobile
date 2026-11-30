import Foundation

/// Syntax colours for code blocks, in desktop's github-light and github-dark colours: comments, strings, numbers,
/// keywords, function names and type names. A small lexer of our own (the same rules as CodeHighlight.kt) instead of
/// desktop's Shiki grammars. Like desktop, blocks over 20,000 characters (UTF-16, as desktop counts) or 500 lines stay
/// plain. Span offsets count Characters, like MarkdownParser.swift.
enum CodeKind { case keyword, str, comment, number, function, type }

struct CodeSpan: Equatable {
    let start: Int
    let end: Int
    let kind: CodeKind
}

let maxHighlightChars = 20_000
let maxHighlightLines = 500

private enum Family { case c, hash, sql, json, markup, css }

private struct Grammar {
    let family: Family
    let keywords: Set<String>
    let lineComments: [[Character]]
    let blockComment: (open: [Character], close: [Character])?
    let quotes: [Character]
    /// Capitalised names are types (C-family languages).
    let types: Bool
}

private let cKeywords: Set<String> = [
    "abstract", "actor", "as", "async", "await", "break", "case", "catch", "class", "const", "continue", "crate",
    "data", "def", "default", "defer", "delete", "do", "dyn", "else", "enum", "export", "extends", "extension",
    "false", "final", "finally", "fn", "for", "from", "fun", "func", "go", "guard", "if", "impl", "implements",
    "import", "in", "init", "inline", "instanceof", "interface", "internal", "is", "let", "loop", "match", "mod",
    "move", "mut", "namespace", "new", "nil", "null", "object", "open", "operator", "override", "package", "private",
    "protected", "protocol", "pub", "public", "readonly", "ref", "repeat", "return", "sealed", "self", "Self", "static",
    "struct", "super", "suspend", "switch", "this", "throw", "throws", "trait", "true", "try", "type", "typeof",
    "undefined", "unsafe", "use", "using", "val", "var", "void", "when", "where", "while", "with", "yield", "chan",
    "range", "select", "map", "of", "satisfies", "keyof", "declare", "get", "set", "lateinit", "companion", "it",
]
private let hashKeywords: Set<String> = [
    "and", "as", "assert", "async", "await", "break", "case", "class", "continue", "def", "del", "do", "done", "elif",
    "else", "esac", "except", "export", "False", "fi", "finally", "for", "from", "function", "global", "if", "import",
    "in", "is", "lambda", "local", "None", "nonlocal", "not", "or", "pass", "raise", "return", "then", "True", "try",
    "while", "with", "yield", "end", "module", "require", "unless", "until", "begin", "rescue", "self", "nil",
    "true", "false", "null", "echo", "exit", "set", "unset", "readonly", "param", "foreach",
]
private let sqlKeywords: Set<String> = [
    "add", "all", "alter", "and", "as", "asc", "between", "by", "case", "create", "delete", "desc", "distinct", "drop",
    "else", "end", "exists", "false", "from", "group", "having", "in", "index", "inner", "insert", "into", "is", "join",
    "left", "like", "limit", "not", "null", "offset", "on", "or", "order", "outer", "primary", "key", "right", "select",
    "set", "table", "then", "true", "union", "update", "values", "view", "when", "where", "with", "references",
    "default", "unique", "integer", "text", "varchar", "boolean",
]
private let jsonKeywords: Set<String> = ["true", "false", "null"]

private func grammar(_ language: String) -> Grammar? {
    switch language.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
    case "kotlin", "kt", "kts", "java", "js", "javascript", "jsx", "mjs", "cjs", "ts", "typescript", "tsx", "swift",
         "rust", "rs", "go", "golang", "c", "h", "cpp", "c++", "cc", "hpp", "cs", "csharp", "scala", "dart", "php",
         "groovy", "gradle", "objc", "objective-c", "zig":
        return Grammar(family: .c, keywords: cKeywords, lineComments: [Array("//")], blockComment: (Array("/*"), Array("*/")),
                       quotes: Array("\"'`"), types: true)
    case "python", "py", "sh", "bash", "zsh", "shell", "console", "ruby", "rb", "yaml", "yml", "toml", "dockerfile",
         "makefile", "make", "perl", "r", "ps1", "powershell", "pwsh", "ini", "conf", "nix", "fish":
        return Grammar(family: .hash, keywords: hashKeywords, lineComments: [Array("#")], blockComment: nil,
                       quotes: Array("\"'"), types: false)
    case "sql", "sqlite", "postgres", "postgresql", "mysql":
        return Grammar(family: .sql, keywords: sqlKeywords, lineComments: [Array("--")], blockComment: (Array("/*"), Array("*/")),
                       quotes: Array("'\""), types: false)
    case "json", "jsonc", "json5":
        return Grammar(family: .json, keywords: jsonKeywords, lineComments: [Array("//")], blockComment: (Array("/*"), Array("*/")),
                       quotes: Array("\""), types: false)
    case "html", "xml", "svg", "vue", "svelte":
        return Grammar(family: .markup, keywords: [], lineComments: [], blockComment: (Array("<!--"), Array("-->")),
                       quotes: Array("\"'"), types: false)
    case "css", "scss", "less":
        return Grammar(family: .css, keywords: [], lineComments: [], blockComment: (Array("/*"), Array("*/")),
                       quotes: Array("\"'"), types: false)
    default:
        return nil
    }
}

// Kotlin's Char tests: a decimal digit (Nd), a letter (L*).
private func isDigit(_ c: Character) -> Bool {
    if let a = c.asciiValue { return a >= 48 && a <= 57 }
    return c.unicodeScalars.first?.properties.generalCategory == .decimalNumber
}

private func isLetter(_ c: Character) -> Bool {
    if let a = c.asciiValue { return (a >= 65 && a <= 90) || (a >= 97 && a <= 122) }
    switch c.unicodeScalars.first?.properties.generalCategory {
    case .uppercaseLetter?, .lowercaseLetter?, .titlecaseLetter?, .modifierLetter?, .otherLetter?: return true
    default: return false
    }
}

private func isLetterOrDigit(_ c: Character) -> Bool { isLetter(c) || isDigit(c) }

private func isWord(_ c: Character) -> Bool { isLetterOrDigit(c) || c == "_" || c == "$" }

/// The coloured ranges of `code`, in order and never overlapping; empty for plain text or a block too large.
func highlightCode(_ language: String, _ code: String) -> [CodeSpan] {
    guard let g = grammar(language) else { return [] }
    if code.utf16.count > maxHighlightChars || code.utf8.lazy.filter({ $0 == 10 }).count >= maxHighlightLines { return [] }
    let s = Array(code)
    let n = s.count
    var spans: [CodeSpan] = []
    func starts(_ mark: [Character], _ at: Int) -> Bool {
        guard at + mark.count <= n else { return false }
        for k in 0..<mark.count where s[at + k] != mark[k] { return false }
        return true
    }
    func find(_ mark: [Character], from: Int) -> Int? {
        var at = from
        while at + mark.count <= n {
            if starts(mark, at) { return at }
            at += 1
        }
        return nil
    }
    var i = 0
    while i < n {
        let c = s[i]
        // Comments.
        if g.lineComments.contains(where: { starts($0, i) && ($0 != ["#"] || i == 0 || !isWord(s[i - 1])) }) {
            var end = i
            while end < n && s[end] != "\n" { end += 1 }
            spans.append(CodeSpan(start: i, end: end, kind: .comment))
            i = end
            continue
        }
        if let block = g.blockComment, starts(block.open, i) {
            let end = find(block.close, from: i + block.open.count).map { $0 + block.close.count } ?? n
            spans.append(CodeSpan(start: i, end: end, kind: .comment))
            i = end
            continue
        }
        // Strings: to the closing quote on the same line (backquotes may span lines), skipping escapes.
        if g.quotes.contains(c) {
            var j = i + 1
            while j < n && s[j] != c {
                if s[j] == "\\" { j += 1 }
                else if s[j] == "\n" && c != "`" { break }
                j += 1
            }
            let end = min(n, j + 1)
            // A JSON string before a colon is a key: drawn as a keyword-coloured name, as github's theme does.
            var k = end
            while k < n && s[k].isWhitespace { k += 1 }
            let key = g.family == .json && k < n && s[k] == ":"
            spans.append(CodeSpan(start: i, end: end, kind: key ? .function : .str))
            i = end
            continue
        }
        // Numbers, not inside a word.
        if isDigit(c) && (i == 0 || !isWord(s[i - 1])) {
            var j = i + 1
            if c == "0" && j < n && (s[j] == "x" || s[j] == "X") {
                j += 1
                while j < n && (isLetterOrDigit(s[j]) || s[j] == "_") { j += 1 }
            } else {
                while j < n && (isDigit(s[j]) || s[j] == "_" || s[j] == ".") { j += 1 }
                if j < n && (s[j] == "e" || s[j] == "E") {
                    j += 1
                    if j < n && (s[j] == "+" || s[j] == "-") { j += 1 }
                    while j < n && isDigit(s[j]) { j += 1 }
                }
                while j < n && isLetter(s[j]) { j += 1 } // suffixes: 10f, 2L, 3u8
            }
            spans.append(CodeSpan(start: i, end: j, kind: .number))
            i = j
            continue
        }
        // Markup tags: the name after < or </.
        if g.family == .markup && c == "<" {
            var j = i + 1
            if j < n && s[j] == "/" { j += 1 }
            let start = j
            while j < n && (isLetterOrDigit(s[j]) || s[j] == "-" || s[j] == ":") { j += 1 }
            if j > start { spans.append(CodeSpan(start: start, end: j, kind: .keyword)) }
            i = j
            continue
        }
        if isWord(c) && !isDigit(c) {
            var j = i + 1
            while j < n && isWord(s[j]) { j += 1 }
            let word = String(s[i..<j])
            let keyword = g.family == .sql ? g.keywords.contains(word.lowercased()) : g.keywords.contains(word)
            var k = j
            while k < n && s[k] == " " { k += 1 }
            if keyword {
                spans.append(CodeSpan(start: i, end: j, kind: .keyword))
            } else if g.family == .css && k < n && s[k] == ":" {
                spans.append(CodeSpan(start: i, end: j, kind: .number))
            } else if k < n && s[k] == "(" && g.family != .json {
                spans.append(CodeSpan(start: i, end: j, kind: .function))
            } else if g.types && c.isUppercase && j - i > 1 {
                spans.append(CodeSpan(start: i, end: j, kind: .type))
            }
            i = j
            continue
        }
        i += 1
    }
    return spans
}
