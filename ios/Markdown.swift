import SwiftUI
import UIKit

/// A least-recently-used map bounded by entry count and by total cost, safe to use from any thread.
private final class BoundedCache<Value>: @unchecked Sendable {
    private final class Node {
        let key: String
        let value: Value
        let cost: Int
        weak var newer: Node?
        weak var older: Node?

        init(key: String, value: Value, cost: Int) {
            self.key = key
            self.value = value
            self.cost = cost
        }
    }

    private let countLimit: Int
    private let costLimit: Int
    private let lock = NSLock()
    private var nodes: [String: Node] = [:]
    private var newest: Node?
    private var oldest: Node?
    private var total = 0

    init(countLimit: Int, costLimit: Int) {
        self.countLimit = countLimit
        self.costLimit = costLimit
    }

    func get(_ key: String) -> Value? {
        lock.lock()
        defer { lock.unlock() }
        guard let node = nodes[key] else { return nil }
        if node !== newest {
            unlink(node)
            push(node)
        }
        return node.value
    }

    func put(_ key: String, _ value: Value, cost: Int) {
        lock.lock()
        defer { lock.unlock() }
        if let old = nodes.removeValue(forKey: key) {
            unlink(old)
            total -= old.cost
        }
        guard cost <= costLimit else { return }
        let node = Node(key: key, value: value, cost: cost)
        nodes[key] = node
        push(node)
        total += cost
        while nodes.count > countLimit || total > costLimit, let last = oldest {
            unlink(last)
            nodes[last.key] = nil
            total -= last.cost
        }
    }

    private func unlink(_ node: Node) {
        let newer = node.newer
        let older = node.older
        if let newer = newer { newer.older = older } else { newest = older }
        if let older = older { older.newer = newer } else { oldest = newer }
        node.newer = nil
        node.older = nil
    }

    private func push(_ node: Node) {
        node.older = newest
        newest?.newer = node
        newest = node
        if oldest == nil { oldest = node }
    }
}

/// The type a line of reply text sits in, so its bold, italic and code runs keep the size around them.
enum InlineFace {
    case body, heading(Int), tableHeader, tableCell

    fileprivate var key: String {
        switch self {
        case .body: return "body"
        case let .heading(level): return "h\(level)"
        case .tableHeader: return "th"
        case .tableCell: return "td"
        }
    }

    var size: CGFloat {
        switch self {
        case .body: return MousseTypeSpecs.body.size
        case let .heading(level): return level == 1 ? 21 : level == 2 ? 19 : level == 3 ? 17 : MousseTypeSpecs.body.size
        case .tableHeader, .tableCell: return 14
        }
    }

    private var strong: Bool {
        switch self {
        case .heading, .tableHeader: return true
        case .body, .tableCell: return false
        }
    }

    private var textStyle: Font.TextStyle {
        if case .heading = self { return .title3 }
        return .body
    }

    /// The font of the whole line.
    var font: Font { .custom(strong ? "Geist-SemiBold" : "Geist-Regular", size: size, relativeTo: textStyle) }

    fileprivate func run(bold: Bool, italic: Bool, code: Bool) -> Font {
        let name = code ? "GeistMono-Regular" : bold || strong ? "Geist-SemiBold" : "Geist-Regular"
        let points = code ? size * 0.88 : size
        if italic { return slantedFont(name, size: points, style: textStyle == .title3 ? .title3 : .body) }
        return .custom(name, size: points, relativeTo: textStyle)
    }
}

/// Geist has no italic face, so italics are Geist slanted as Android draws them (a 12° shear), at the Dynamic Type size.
func slantedFont(_ name: String, size: CGFloat, style: UIFont.TextStyle) -> Font {
    let points = UIFontMetrics(forTextStyle: style).scaledValue(for: size)
    let upright = UIFont(name: name, size: points) ?? .systemFont(ofSize: points)
    let shear = CGAffineTransform(a: 1, b: 0, c: tan(12 * .pi / 180), d: 1, tx: 0, ty: 0)
    return Font(UIFont(descriptor: upright.fontDescriptor.withMatrix(shear), size: points) as CTFont)
}

/// Parsed replies, kept by their text so a row scrolled back, a thread opened again or a reply that streams on is never
/// parsed twice. Each cache is bounded by count and size: an entry counts its text (UTF-16 bytes, at least 1 KB for
/// blocks and 256 bytes for the rest) against 4 MB of blocks, 2 MB of inline parses and 2 MB of code colours. The
/// attributed text drawn from them is kept too (4 MB), so drawing a row is a lookup.
enum MarkdownCache {
    private static let blockCache = BoundedCache<[MdBlock]>(countLimit: 4096, costLimit: 4 * 1024 * 1024)
    private static let inlineCache = BoundedCache<(text: String, spans: [MdSpan])>(countLimit: 8192, costLimit: 2 * 1024 * 1024)
    private static let codeCache = BoundedCache<[CodeSpan]>(countLimit: 8192, costLimit: 2 * 1024 * 1024)
    private static let styledCache = BoundedCache<AttributedString>(countLimit: 8192, costLimit: 4 * 1024 * 1024)

    static func peek(_ text: String) -> [MdBlock]? { blockCache.get(text) }

    /// Parses `text` with every inline and code block in it; call off the main thread.
    static func parse(_ text: String) -> [MdBlock] {
        if let cached = peek(text) { return cached }
        let parsed = parseMarkdown(text)
        for block in parsed {
            switch block {
            case let .paragraph(value): _ = styled(value, .body)
            case let .heading(level, value): _ = styled(value, .heading(level))
            case let .item(_, _, value): _ = styled(value, .body)
            case let .quote(value): _ = parse(value)
            case let .table(header, rows):
                for cell in header { _ = styled(cell, .tableHeader) }
                for row in rows { for cell in row { _ = styled(cell, .tableCell) } }
            case let .code(language, code): _ = styledCode(language, code)
            case .rule: break
            }
        }
        blockCache.put(text, parsed, cost: max(1024, text.utf16.count * 2))
        return parsed
    }

    static func inline(_ source: String) -> (text: String, spans: [MdSpan]) {
        if let cached = inlineCache.get(source) { return cached }
        let parsed = parseInline(source)
        inlineCache.put(source, parsed, cost: max(256, source.utf16.count * 2))
        return parsed
    }

    static func highlight(_ language: String, _ code: String) -> [CodeSpan] {
        let key = language + "\u{0}" + code
        if let cached = codeCache.get(key) { return cached }
        let spans = highlightCode(language, code)
        codeCache.put(key, spans, cost: max(256, key.utf16.count * 2))
        return spans
    }

    /// `source` with its inline Markdown styled for `face`.
    static func styled(_ source: String, _ face: InlineFace) -> AttributedString {
        let key = face.key + "\u{0}" + source
        if let cached = styledCache.get(key) { return cached }
        let (text, runs) = buildInline(source, face)
        styledCache.put(key, text, cost: max(256, key.utf16.count * 2 + runs * 64))
        return text
    }

    /// `code` in its syntax colours.
    static func styledCode(_ language: String, _ code: String) -> AttributedString {
        let key = "code\u{0}" + language + "\u{0}" + code
        if let cached = styledCache.get(key) { return cached }
        let (text, runs) = buildCode(language, code)
        styledCache.put(key, text, cost: max(256, key.utf16.count * 2 + runs * 64))
        return text
    }

    /// Parses replies ahead of drawing them, so scrolling finds them ready.
    static func warm(_ texts: [String]) async {
        await Task.detached(priority: .userInitiated) {
            for text in texts where !text.isEmpty { _ = MarkdownCache.parse(text) }
        }.value
    }

    /// Spans are Character offsets, so the text is cut into pieces at their edges, walking it once.
    private static func buildInline(_ source: String, _ face: InlineFace) -> (AttributedString, Int) {
        let parsed = inline(source)
        let text = parsed.text
        let count = text.count
        let spans = parsed.spans.filter { $0.start >= 0 && $0.start < $0.end && $0.end <= count }
        guard !spans.isEmpty else { return (AttributedString(text), 1) }
        var cuts: Set<Int> = [0, count]
        for span in spans {
            cuts.insert(span.start)
            cuts.insert(span.end)
        }
        let points = cuts.sorted()
        var out = AttributedString()
        var index = text.startIndex
        for (lower, upper) in zip(points, points.dropFirst()) {
            let next = text.index(index, offsetBy: upper - lower)
            var piece = AttributedString(String(text[index..<next]))
            index = next
            var bold = false, italic = false, code = false, strike = false, link = false
            var url: URL?
            for span in spans where span.start <= lower && upper <= span.end {
                switch span.style {
                case .bold: bold = true
                case .italic: italic = true
                case .code: code = true
                case .strike: strike = true
                case .link:
                    link = true
                    if let target = span.url, target.hasPrefix("http://") || target.hasPrefix("https://") {
                        url = URL(string: target)
                    } else if let target = span.url, target.lowercased().hasPrefix(mousseScheme), parseMousseLink(href: target) != nil {
                        // A Mousse address the core reads is a place in the app: the screen's link host opens it there
                        // (ThreadLinks.swift), and the message shows it as a chip too (MessageLinks.swift).
                        url = URL(string: target)
                    }
                }
            }
            if bold || italic || code { piece.font = face.run(bold: bold, italic: italic, code: code) }
            if code { piece.backgroundColor = MousseColor.pressed }
            if strike { piece.strikethroughStyle = Text.LineStyle.single }
            if link {
                piece.foregroundColor = MousseColor.accentText
                if let url = url { piece.link = url }
            } else if bold || code {
                piece.foregroundColor = MousseColor.text
            }
            out.append(piece)
        }
        return (out, points.count)
    }

    private static func buildCode(_ language: String, _ code: String) -> (AttributedString, Int) {
        guard !code.isEmpty else { return (AttributedString(" "), 1) }
        let spans = highlight(language, code)
        var out = AttributedString()
        var index = code.startIndex
        var offset = 0
        for span in spans where span.start >= offset && span.start < span.end {
            guard let start = code.index(index, offsetBy: span.start - offset, limitedBy: code.endIndex),
                  let end = code.index(start, offsetBy: span.end - span.start, limitedBy: code.endIndex) else { break }
            if index < start { out.append(AttributedString(String(code[index..<start]))) }
            var piece = AttributedString(String(code[start..<end]))
            piece.foregroundColor = codeColor(span.kind)
            if span.kind == .comment { piece.font = slantedFont("GeistMono-Regular", size: MousseTypeSpecs.code.size, style: .body) }
            out.append(piece)
            index = end
            offset = span.end
        }
        if index < code.endIndex { out.append(AttributedString(String(code[index...]))) }
        return (out, spans.count * 2 + 1)
    }
}

private func codeColor(_ kind: CodeKind) -> Color {
    switch kind {
    case .keyword: return MousseColor.codeKeyword
    case .str: return MousseColor.codeString
    case .comment: return MousseColor.codeComment
    case .number: return MousseColor.codeNumber
    case .function: return MousseColor.codeFunction
    case .type: return MousseColor.codeType
    }
}

/// A line of reply text with its inline Markdown styled, built once per text. The colour comes from the Text's own
/// foreground style, as in a reply; `base` stays for callers.
func inlineText(_ source: String, base: Color = MousseColor.textReply) -> AttributedString {
    MarkdownCache.styled(source, .body)
}

/// A short reply met before the background pass reached it is parsed in place: well under a millisecond.
private let parseInPlaceChars = 1500

/// A reply drawn the way desktop's `.an-markdown` draws it: no bubble, 10pt between blocks. It is parsed off the main
/// thread; while a reply streams, the last parse stays on screen until the next one is ready, so it grows without
/// flicker, and its last code block stays plain until it is complete.
private struct MarkdownParsedKey: EnvironmentKey {
    static let defaultValue: (() -> Void)? = nil
}

extension EnvironmentValues {
    /// Called when a reply parsed off the main thread is drawn, so a transcript can keep its end in view as rows grow.
    var markdownParsed: (() -> Void)? {
        get { self[MarkdownParsedKey.self] }
        set { self[MarkdownParsedKey.self] = newValue }
    }
}

struct MarkdownView: View {
    let text: String
    let color: Color
    let streaming: Bool
    @State private var shown: [MdBlock]?
    @Environment(\.markdownParsed) private var parsedHere

    init(text: String, color: Color = MousseColor.textReply, streaming: Bool = false) {
        self.text = text
        self.color = color
        self.streaming = streaming
    }

    var body: some View {
        let cached = MarkdownCache.peek(text)
        let source = text
        Group {
            if let blocks = current(cached) {
                content(blocks)
            } else {
                // A long reply not parsed yet shows as plain text for the moment that takes.
                Text(verbatim: text).font(MousseType.body).foregroundStyle(color).lineSpacing(4)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .task(id: text) {
            guard cached == nil else { return }
            let parsed = await Task.detached(priority: .userInitiated) { MarkdownCache.parse(source) }.value
            guard !Task.isCancelled else { return }
            await MainActor.run {
                shown = parsed
                parsedHere?()
            }
        }
    }

    private func current(_ cached: [MdBlock]?) -> [MdBlock]? {
        if let cached = cached { return cached }
        if let shown = shown { return shown }
        return text.utf16.count <= parseInPlaceChars ? MarkdownCache.parse(text) : nil
    }

    private func content(_ blocks: [MdBlock]) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            ForEach(Array(blocks.enumerated()), id: \.offset) { index, block in
                switch block {
                case let .paragraph(value):
                    Text(MarkdownCache.styled(value, .body)).font(MousseType.body).foregroundStyle(color).lineSpacing(4)
                case let .heading(level, value):
                    Text(MarkdownCache.styled(value, .heading(level)))
                        .font(InlineFace.heading(level).font)
                        .foregroundStyle(MousseColor.text)
                        .padding(.top, level <= 2 ? 6 : 2)
                        .accessibilityAddTraits(.isHeader)
                case let .item(marker, depth, value):
                    MarkdownItem(marker: marker, text: value, color: color)
                        .padding(.leading, CGFloat(depth * 18))
                case let .code(language, code):
                    CodeBlock(language: language, code: code, highlighted: !streaming || index != blocks.count - 1)
                case let .quote(value):
                    MarkdownView(text: value, color: MousseColor.textSecondary)
                        .padding(.leading, 14)
                        .overlay(alignment: .leading) {
                            Rectangle().fill(MousseColor.textSecondary.opacity(0.35)).frame(width: 2)
                        }
                case let .table(header, rows):
                    MarkdownTable(header: header, rows: rows)
                case .rule:
                    Rectangle().fill(MousseColor.line).frame(height: 1).padding(.vertical, 4)
                }
            }
        }
    }
}

private struct MarkdownItem: View {
    let marker: String
    let text: String
    let color: Color

    var body: some View {
        if marker == "[ ]" || marker == "[x]" {
            HStack(alignment: .top, spacing: 0) {
                TaskBox(done: marker == "[x]")
                Text(MarkdownCache.styled(text, .body)).font(MousseType.body).lineSpacing(4)
                    .foregroundStyle(marker == "[x]" ? MousseColor.textSecondary : color)
            }
        } else {
            HStack(alignment: .firstTextBaseline, spacing: 0) {
                Text(marker).font(MousseType.body).foregroundStyle(MousseColor.textMuted)
                    .frame(width: marker == "•" ? 18 : 26, alignment: .leading)
                Text(MarkdownCache.styled(text, .body)).font(MousseType.body).foregroundStyle(color).lineSpacing(4)
            }
        }
    }
}

/// A task list's box: desktop's 16pt checkbox, filled with a check when done.
private struct TaskBox: View {
    let done: Bool

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 4)
        ZStack {
            shape.fill(done ? MousseColor.accentDeep : Color.clear)
            shape.strokeBorder(done ? MousseColor.accentDeep : MousseColor.textSecondary.opacity(0.6), lineWidth: 1.5)
            if done { IconView(icon: MousseIcons.check, size: 12, color: .white, weight: 2.6) }
        }
        .frame(width: 16, height: 16)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(done ? "Done" : "Not done")
        .padding(.top, 3)
        .frame(width: 26, alignment: .topLeading)
    }
}

/// Desktop's code block: a quiet sunken card with the language and Copy code on top, and code in its syntax colours
/// that scrolls sideways. Math and Mermaid show their source, labelled, as the phone has no renderer for them. A block
/// still streaming in stays plain until it is complete.
struct CodeBlock: View {
    let language: String
    let code: String
    var highlighted: Bool = true

    private var label: String {
        switch language.lowercased() {
        case "": return "code"
        case "math", "latex", "tex": return "math"
        case "mermaid": return "mermaid diagram"
        default: return language
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Text(label).font(MousseType.codeSmall).foregroundStyle(MousseColor.textMuted).lineLimit(1)
                Spacer(minLength: 0)
                CopyButton("Copy code") { code }
            }
            .padding(.leading, 12)
            ScrollView(.horizontal, showsIndicators: false) {
                codeText
                    .font(MousseType.code)
                    .foregroundStyle(MousseColor.text)
                    // Every line at its full length: the block scrolls sideways and never wraps or cuts a line.
                    .fixedSize()
                    .textSelection(.enabled)
                    .padding(.horizontal, 14).padding(.bottom, 12)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(MousseColor.sunken, in: RoundedRectangle(cornerRadius: MousseTokens.radiusCode, style: .continuous))
    }

    private var codeText: Text {
        highlighted ? Text(MarkdownCache.styledCode(language, code)) : Text(verbatim: code.isEmpty ? " " : code)
    }
}

private struct MarkdownTable: View {
    let header: [String]
    let rows: [[String]]

    var body: some View {
        let all = [header] + rows
        let columns = all.map(\.count).max() ?? 0
        let widths = (0..<columns).map { index in
            CGFloat(min(240, max(64, (all.map { $0.count > index ? $0[index].count : 0 }.max() ?? 0) * 8 + 24)))
        }
        let total = widths.reduce(0, +)
        ScrollView(.horizontal, showsIndicators: false) {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(all.enumerated()), id: \.offset) { rowIndex, row in
                    let face: InlineFace = rowIndex == 0 ? .tableHeader : .tableCell
                    HStack(alignment: .top, spacing: 0) {
                        ForEach(0..<columns, id: \.self) { index in
                            Text(MarkdownCache.styled(index < row.count ? row[index] : "", face))
                                .font(face.font)
                                .foregroundStyle(rowIndex == 0 ? MousseColor.text : MousseColor.textReply)
                                .lineSpacing(2.5)
                                .padding(.trailing, 12)
                                .frame(width: widths[index], alignment: .leading)
                        }
                    }
                    .padding(.vertical, 7)
                    Rectangle().fill(rowIndex == 0 ? MousseColor.lineStrong : MousseColor.line).frame(width: total, height: 1)
                }
            }
        }
    }
}
