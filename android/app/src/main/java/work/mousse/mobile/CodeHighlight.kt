package work.mousse.mobile

/**
 * Syntax colours for code blocks, in desktop's github-light and github-dark colours: comments, strings, numbers,
 * keywords, function names and type names. A small lexer of our own (the same rules as CodeHighlight.swift) instead of
 * desktop's Shiki grammars. Like desktop, blocks over 20,000 characters or 500 lines stay plain.
 */
internal enum class CodeKind { Keyword, Str, Comment, Number, Function, Type }

internal data class CodeSpan(val start: Int, val end: Int, val kind: CodeKind)

internal const val MAX_HIGHLIGHT_CHARS = 20_000
internal const val MAX_HIGHLIGHT_LINES = 500

private enum class Family { C, Hash, Sql, Json, Markup, Css }

private class Grammar(
    val family: Family,
    val keywords: Set<String>,
    val lineComments: List<String>,
    val blockComment: Pair<String, String>?,
    val quotes: String,
    /** Capitalised names are types (C-family languages). */
    val types: Boolean,
)

private val cKeywords = setOf(
    "abstract", "actor", "as", "async", "await", "break", "case", "catch", "class", "const", "continue", "crate",
    "data", "def", "default", "defer", "delete", "do", "dyn", "else", "enum", "export", "extends", "extension",
    "false", "final", "finally", "fn", "for", "from", "fun", "func", "go", "guard", "if", "impl", "implements",
    "import", "in", "init", "inline", "instanceof", "interface", "internal", "is", "let", "loop", "match", "mod",
    "move", "mut", "namespace", "new", "nil", "null", "object", "open", "operator", "override", "package", "private",
    "protected", "protocol", "pub", "public", "readonly", "ref", "repeat", "return", "sealed", "self", "Self", "static",
    "struct", "super", "suspend", "switch", "this", "throw", "throws", "trait", "true", "try", "type", "typeof",
    "undefined", "unsafe", "use", "using", "val", "var", "void", "when", "where", "while", "with", "yield", "chan",
    "range", "select", "map", "of", "satisfies", "keyof", "declare", "get", "set", "lateinit", "companion", "it",
)
private val hashKeywords = setOf(
    "and", "as", "assert", "async", "await", "break", "case", "class", "continue", "def", "del", "do", "done", "elif",
    "else", "esac", "except", "export", "False", "fi", "finally", "for", "from", "function", "global", "if", "import",
    "in", "is", "lambda", "local", "None", "nonlocal", "not", "or", "pass", "raise", "return", "then", "True", "try",
    "while", "with", "yield", "end", "module", "require", "unless", "until", "begin", "rescue", "self", "nil",
    "true", "false", "null", "echo", "exit", "set", "unset", "readonly", "param", "foreach",
)
private val sqlKeywords = setOf(
    "add", "all", "alter", "and", "as", "asc", "between", "by", "case", "create", "delete", "desc", "distinct", "drop",
    "else", "end", "exists", "false", "from", "group", "having", "in", "index", "inner", "insert", "into", "is", "join",
    "left", "like", "limit", "not", "null", "offset", "on", "or", "order", "outer", "primary", "key", "right", "select",
    "set", "table", "then", "true", "union", "update", "values", "view", "when", "where", "with", "references",
    "default", "unique", "integer", "text", "varchar", "boolean",
)
private val jsonKeywords = setOf("true", "false", "null")

private fun grammar(language: String): Grammar? {
    val lang = language.trim().lowercase()
    return when (lang) {
        "kotlin", "kt", "kts", "java", "js", "javascript", "jsx", "mjs", "cjs", "ts", "typescript", "tsx", "swift",
        "rust", "rs", "go", "golang", "c", "h", "cpp", "c++", "cc", "hpp", "cs", "csharp", "scala", "dart", "php",
        "groovy", "gradle", "objc", "objective-c", "zig",
        -> Grammar(Family.C, cKeywords, listOf("//"), "/*" to "*/", "\"'`", types = true)
        "python", "py", "sh", "bash", "zsh", "shell", "console", "ruby", "rb", "yaml", "yml", "toml", "dockerfile",
        "makefile", "make", "perl", "r", "ps1", "powershell", "pwsh", "ini", "conf", "nix", "fish",
        -> Grammar(Family.Hash, hashKeywords, listOf("#"), null, "\"'", types = false)
        "sql", "sqlite", "postgres", "postgresql", "mysql" ->
            Grammar(Family.Sql, sqlKeywords, listOf("--"), "/*" to "*/", "'\"", types = false)
        "json", "jsonc", "json5" -> Grammar(Family.Json, jsonKeywords, listOf("//"), "/*" to "*/", "\"", types = false)
        "html", "xml", "svg", "vue", "svelte" -> Grammar(Family.Markup, emptySet(), emptyList(), "<!--" to "-->", "\"'", types = false)
        "css", "scss", "less" -> Grammar(Family.Css, emptySet(), emptyList(), "/*" to "*/", "\"'", types = false)
        else -> null
    }
}

/** The coloured ranges of [code], in order and never overlapping; empty for plain text or a block too large. */
internal fun highlightCode(language: String, code: String): List<CodeSpan> {
    val g = grammar(language) ?: return emptyList()
    if (code.length > MAX_HIGHLIGHT_CHARS || code.count { it == '\n' } >= MAX_HIGHLIGHT_LINES) return emptyList()
    val spans = mutableListOf<CodeSpan>()
    var i = 0
    val n = code.length
    fun isWord(c: Char) = c.isLetterOrDigit() || c == '_' || c == '$'
    while (i < n) {
        val c = code[i]
        // Comments.
        val line = g.lineComments.firstOrNull { code.startsWith(it, i) && (it != "#" || i == 0 || !isWord(code[i - 1])) }
        if (line != null) {
            val end = code.indexOf('\n', i).let { if (it < 0) n else it }
            spans += CodeSpan(i, end, CodeKind.Comment)
            i = end
            continue
        }
        val block = g.blockComment
        if (block != null && code.startsWith(block.first, i)) {
            val close = code.indexOf(block.second, i + block.first.length)
            val end = if (close < 0) n else close + block.second.length
            spans += CodeSpan(i, end, CodeKind.Comment)
            i = end
            continue
        }
        // Strings: to the closing quote on the same line (backquotes may span lines), skipping escapes.
        if (c in g.quotes) {
            var j = i + 1
            while (j < n && code[j] != c) {
                if (code[j] == '\\') j++
                else if (code[j] == '\n' && c != '`') break
                j++
            }
            val end = minOf(n, j + 1)
            // A JSON string before a colon is a key: drawn as a keyword-coloured name, as github's theme does.
            val key = g.family == Family.Json && code.substring(end).trimStart().startsWith(":")
            spans += CodeSpan(i, end, if (key) CodeKind.Function else CodeKind.Str)
            i = end
            continue
        }
        // Numbers, not inside a word.
        if (c.isDigit() && (i == 0 || !isWord(code[i - 1]))) {
            var j = i + 1
            if (c == '0' && j < n && (code[j] == 'x' || code[j] == 'X')) {
                j++
                while (j < n && (code[j].isLetterOrDigit() || code[j] == '_')) j++
            } else {
                while (j < n && (code[j].isDigit() || code[j] == '_' || code[j] == '.')) j++
                if (j < n && (code[j] == 'e' || code[j] == 'E')) {
                    j++
                    if (j < n && (code[j] == '+' || code[j] == '-')) j++
                    while (j < n && code[j].isDigit()) j++
                }
                while (j < n && code[j].isLetter()) j++ // suffixes: 10f, 2L, 3u8
            }
            spans += CodeSpan(i, j, CodeKind.Number)
            i = j
            continue
        }
        // Markup tags: the name after < or </.
        if (g.family == Family.Markup && c == '<') {
            var j = i + 1
            if (j < n && code[j] == '/') j++
            val start = j
            while (j < n && (code[j].isLetterOrDigit() || code[j] == '-' || code[j] == ':')) j++
            if (j > start) spans += CodeSpan(start, j, CodeKind.Keyword)
            i = j
            continue
        }
        if (isWord(c) && !c.isDigit()) {
            var j = i + 1
            while (j < n && isWord(code[j])) j++
            val word = code.substring(i, j)
            val keyword = if (g.family == Family.Sql) word.lowercase() in g.keywords else word in g.keywords
            var k = j
            while (k < n && code[k] == ' ') k++
            when {
                keyword -> spans += CodeSpan(i, j, CodeKind.Keyword)
                g.family == Family.Css && k < n && code[k] == ':' -> spans += CodeSpan(i, j, CodeKind.Number)
                k < n && code[k] == '(' && g.family != Family.Json -> spans += CodeSpan(i, j, CodeKind.Function)
                g.types && word[0].isUpperCase() && word.length > 1 -> spans += CodeSpan(i, j, CodeKind.Type)
            }
            i = j
            continue
        }
        i++
    }
    return spans
}
