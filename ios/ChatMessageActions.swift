import SwiftUI
import UIKit
import AVFoundation
import Combine

/// What a reply answers while it is being written. `messageId` goes as a bot message's `replyTo`; `quote` goes into the
/// text as a Markdown quote (a thread reply, or words picked with Select text), as desktop sends both.
struct ReplyDraft: Equatable {
    let title: String
    let snippet: String
    var messageId: String? = nil
    var quote: String? = nil
}

/// A message the actions work on: its id and its words.
struct ActionMessage {
    let id: String
    let text: String
    /// The words of a message the phone shortened, read from its computer.
    var fullText: (() async -> String?)? = nil
}

/// The selection of a chat's messages (long press, then taps), and the one message whose words are open for picking
/// with Select text.
final class MessageSelection: ObservableObject {
    @Published var ids: [String] = []
    @Published var textOf: String?

    var active: Bool { !ids.isEmpty }
    /// The top bar is the selection's while messages are selected or one is open for picking.
    var showing: Bool { active || textOf != nil }

    func toggle(_ id: String) {
        if let index = ids.firstIndex(of: id) { ids.remove(at: index) } else { ids.append(id) }
    }

    func clear() {
        ids = []
    }
}

/// The words of `messages` (oldest first) as one text, the full text of any the phone shortened.
func wordsOf(_ messages: [ActionMessage]) async -> String {
    var texts: [String] = []
    for message in messages {
        texts.append(await message.fullText?() ?? message.text)
    }
    return copiedText(texts: texts)
}

private func firstLine(_ text: String) -> String {
    text.split(separator: "\n").first { !$0.trimmingCharacters(in: .whitespaces).isEmpty }.map(String.init) ?? ""
}

/// A thread reply to a whole message: its words as the quote.
func threadReply(title: String, text: String) -> ReplyDraft {
    let quote = replyQuoteOf(text: text)
    return ReplyDraft(title: title, snippet: firstLine(quote), quote: quote)
}

/// A reply that quotes words picked with Select text.
func quoteReply(title: String, picked: String) -> ReplyDraft {
    let quote = picked.trimmingCharacters(in: .whitespacesAndNewlines)
    return ReplyDraft(title: title, snippet: firstLine(quote), quote: quote)
}

/// A sent message's words, with a reply's quote (a `>` paragraph, as desktop writes it) as a part of its own. Text with
/// no `>` at all has none, so it skips the call.
func sentParts(_ text: String) -> [MobileTextPart] {
    text.contains(">") ? sentQuotes(text: text) : [MobileTextPart(quote: false, text: text)]
}

/// What the phone's voice is reading: which message, and whether it is paused.
struct Speaking: Equatable {
    let id: String
    let title: String
    var paused: Bool
}

/// Read aloud with the phone's own voice (AVSpeechSynthesizer), never Mousse's: one message at a time, a paragraph per
/// utterance. A new message stops the one before. In the background it reads on for 30 seconds, then stops.
final class ReadAloud: NSObject, ObservableObject, AVSpeechSynthesizerDelegate {
    @Published private(set) var speaking: Speaking?
    private let voice = AVSpeechSynthesizer()
    private var queued: [AVSpeechUtterance] = []
    private var audioActive = false
    private var background: UIBackgroundTaskIdentifier = .invalid
    private var stopper: Timer?
    private var watching: Set<AnyCancellable> = []
    private static let backgroundSeconds: TimeInterval = 30

    override init() {
        super.init()
        voice.delegate = self
        NotificationCenter.default.publisher(for: UIApplication.didEnterBackgroundNotification)
            .sink { [weak self] _ in self?.backgrounded(true) }
            .store(in: &watching)
        NotificationCenter.default.publisher(for: UIApplication.willEnterForegroundNotification)
            .sink { [weak self] _ in self?.backgrounded(false) }
            .store(in: &watching)
    }

    deinit {
        voice.stopSpeaking(at: .immediate)
        stopper?.invalidate()
        if audioActive { try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation) }
        if background != .invalid { UIApplication.shared.endBackgroundTask(background) }
    }

    /// Reads `text` (Markdown) aloud.
    func speak(id: String, title: String, text: String) {
        voice.stopSpeaking(at: .immediate)
        let paragraphs = spokenText(text: text).components(separatedBy: "\n\n")
            .filter { !$0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
        guard !paragraphs.isEmpty else {
            stop()
            return
        }
        let audio = AVAudioSession.sharedInstance()
        try? audio.setCategory(.playback, mode: .spokenAudio, options: [.duckOthers])
        try? audio.setActive(true)
        audioActive = true
        queued = paragraphs.map { AVSpeechUtterance(string: $0) }
        speaking = Speaking(id: id, title: title, paused: false)
        for utterance in queued { voice.speak(utterance) }
    }

    /// Debug demo mode only: shows the bar for `id` without a voice.
    func pretend(id: String, title: String) {
        speaking = Speaking(id: id, title: title, paused: false)
    }

    func pauseOrResume() {
        guard var current = speaking else { return }
        if current.paused {
            voice.continueSpeaking()
        } else {
            voice.pauseSpeaking(at: .word)
        }
        current.paused.toggle()
        speaking = current
    }

    func stop() {
        voice.stopSpeaking(at: .immediate)
        queued = []
        speaking = nil
        done()
    }

    private func done() {
        stopper?.invalidate()
        stopper = nil
        if audioActive {
            audioActive = false
            try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        }
        endBackground()
    }

    private func endBackground() {
        guard background != .invalid else { return }
        UIApplication.shared.endBackgroundTask(background)
        background = .invalid
    }

    /// Leaving the app lets the voice go on for a little while, then stops it.
    private func backgrounded(_ gone: Bool) {
        stopper?.invalidate()
        stopper = nil
        endBackground()
        guard gone, speaking != nil else { return }
        background = UIApplication.shared.beginBackgroundTask(withName: "Read aloud") { [weak self] in self?.stop() }
        stopper = Timer.scheduledTimer(withTimeInterval: Self.backgroundSeconds, repeats: false) { [weak self] _ in
            self?.stop()
        }
    }

    func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        DispatchQueue.main.async { [weak self] in
            guard let self, utterance === self.queued.last, self.speaking != nil else { return }
            self.queued = []
            self.speaking = nil
            self.done()
        }
    }
}

/// The chat's top bar while messages are selected: close and how many, then Reply (one message), Copy, Read aloud (one)
/// and Share, with Select text in the menu. While one message's words are open for picking it reads "Select text" with
/// Done.
struct MessageSelectionBar: View {
    @ObservedObject var selection: MessageSelection
    /// The selected messages in the transcript's order.
    let picked: [ActionMessage]
    let voice: ReadAloud
    let titleOf: (ActionMessage) -> String
    let reply: ((ActionMessage) -> Void)?

    var body: some View {
        if !selection.active {
            SelectionBar(count: 0, onClose: { selection.textOf = nil }, title: "Select text", closeLabel: "Done") { EmptyView() }
        } else {
            let one = picked.count == 1 ? picked.first : nil
            SelectionBar(count: selection.ids.count, onClose: { selection.clear() }, overflow: overflow(one)) {
                if let one, let reply {
                    IconButton(icon: MousseIcons.reply, label: "Reply", color: MousseColor.text) {
                        reply(one)
                        selection.clear()
                    }
                }
                IconButton(icon: MousseIcons.copy, label: "Copy", color: MousseColor.text) {
                    let messages = picked
                    Task { @MainActor in
                        UIPasteboard.general.string = await wordsOf(messages)
                        UIAccessibility.post(notification: .announcement, argument: messages.count == 1 ? "Message copied" : "Messages copied")
                    }
                    selection.clear()
                }
                .disabled(picked.isEmpty)
                if let one {
                    IconButton(icon: MousseIcons.speaker, label: "Read aloud", color: MousseColor.text) {
                        let title = titleOf(one)
                        Task { @MainActor in
                            let words = await one.fullText?() ?? one.text
                            voice.speak(id: one.id, title: title, text: words)
                        }
                        selection.clear()
                    }
                }
                IconButton(icon: MousseIcons.share, label: "Share", color: MousseColor.text) {
                    let messages = picked
                    Task { @MainActor in shareText(await wordsOf(messages)) }
                    selection.clear()
                }
                .disabled(picked.isEmpty)
            }
        }
    }

    private func overflow(_ one: ActionMessage?) -> [BarAction] {
        guard let one else { return [] }
        return [BarAction(icon: MousseIcons.textSelect, label: "Select text") {
            selection.textOf = one.id
            selection.clear()
        }]
    }
}

/// The bar over the composer while the phone's voice reads a message.
struct ReadAloudBar: View {
    @ObservedObject var voice: ReadAloud

    var body: some View {
        if let speaking = voice.speaking {
            VStack(spacing: 0) {
                Hairline()
                SpeechBar(title: speaking.title, speaking: !speaking.paused, onPauseResume: voice.pauseOrResume, onStop: voice.stop)
            }
        }
    }
}

private struct MessageActionsStartKey: EnvironmentKey {
    static let defaultValue: String? = nil
}

extension EnvironmentValues {
    /// Debug demo mode only: the message action a chat opens with, on its newest messages: `select` (one), `select2`
    /// (two), `reply`, `quote` (a reply quoting picked words), `text` (Select text), `speak` (the Read aloud bar,
    /// without a voice) or `react` (the newest message that takes a reaction, selected, with its quick reactions).
    var messageActionsStart: String? {
        get { self[MessageActionsStartKey.self] }
        set { self[MessageActionsStartKey.self] = newValue }
    }
}

/// Puts a chat in the demo's starting `state`; `newest` are its actionable messages, newest first, and `reactable` the
/// newest that takes a reaction. `reply` gets the message and, for `quote`, the words picked from it.
func startMessageActions(_ state: String?, newest: [ActionMessage], selection: MessageSelection, voice: ReadAloud,
                         reactable: ActionMessage? = nil, reply: (ActionMessage, String?) -> Void) {
    guard let state, let first = newest.first else { return }
    switch state {
    case "select": selection.ids = [first.id]
    case "select2": selection.ids = newest.prefix(2).reversed().map(\.id)
    case "reply": reply(first, nil)
    case "quote": reply(first, String(firstLine(first.text).prefix(80)))
    case "text": selection.textOf = first.id
    case "speak": voice.pretend(id: first.id, title: quoteLine(text: first.text))
    case "react": selection.ids = [(reactable ?? first).id]
    default: break
    }
}

// Select text: a message's words as one attributed text for the system's handles (MousseUI's SelectableText).

private func scaledFont(_ name: String, _ size: CGFloat, _ style: UIFont.TextStyle = .body) -> UIFont {
    let points = UIFontMetrics(forTextStyle: style).scaledValue(for: size)
    return UIFont(name: name, size: points) ?? .systemFont(ofSize: points)
}

private func paragraphStyle(indent: CGFloat = 0, spacing: CGFloat = 10) -> NSParagraphStyle {
    let style = NSMutableParagraphStyle()
    style.lineSpacing = 4
    style.paragraphSpacing = spacing
    style.firstLineHeadIndent = indent
    style.headIndent = indent
    return style
}

/// The break between two paragraphs, in the body's size so it adds no height of its own.
private func paragraphBreak() -> NSAttributedString {
    NSAttributedString(string: "\n", attributes: [.font: scaledFont("Geist-Regular", MousseTypeSpecs.body.size)])
}

/// A line of Markdown with its inline styles: bold, italic, code, struck and linked runs.
private func inlineWords(_ source: String, size: CGFloat, strong: Bool, color: UIColor) -> NSMutableAttributedString {
    let parsed = MarkdownCache.inline(source)
    let text = parsed.text
    let out = NSMutableAttributedString(string: text, attributes: [
        .font: scaledFont(strong ? "Geist-SemiBold" : "Geist-Regular", size), .foregroundColor: color,
    ])
    let count = text.count
    for span in parsed.spans where span.start >= 0 && span.start < span.end && span.end <= count {
        let lower = text.index(text.startIndex, offsetBy: span.start)
        let upper = text.index(lower, offsetBy: span.end - span.start)
        let range = NSRange(lower..<upper, in: text)
        switch span.style {
        case .bold:
            out.addAttributes([.font: scaledFont("Geist-SemiBold", size), .foregroundColor: UIColor(MousseColor.text)], range: range)
        case .italic: out.addAttribute(.obliqueness, value: 0.21, range: range)
        case .code:
            out.addAttributes([.font: scaledFont("GeistMono-Regular", size * 0.88), .backgroundColor: UIColor(MousseColor.pressed)],
                              range: range)
        case .strike: out.addAttribute(.strikethroughStyle, value: NSUnderlineStyle.single.rawValue, range: range)
        case .link: out.addAttribute(.foregroundColor, value: UIColor(MousseColor.accentText), range: range)
        }
    }
    return out
}

private func appendBlocks(_ blocks: [MdBlock], to out: NSMutableAttributedString, color: UIColor, indent: CGFloat) {
    for block in blocks {
        if out.length > 0 { out.append(paragraphBreak()) }
        let start = out.length
        var style = paragraphStyle(indent: indent)
        switch block {
        case let .paragraph(value):
            out.append(inlineWords(value, size: InlineFace.body.size, strong: false, color: color))
        case let .heading(level, value):
            out.append(inlineWords(value, size: InlineFace.heading(level).size, strong: true, color: UIColor(MousseColor.text)))
        case let .item(marker, depth, value):
            let mark = marker == "[x]" ? "☑︎ " : marker == "[ ]" ? "☐ " : marker + " "
            let line = NSMutableAttributedString(string: mark, attributes: [
                .font: scaledFont("Geist-Regular", InlineFace.body.size), .foregroundColor: UIColor(MousseColor.textMuted),
            ])
            line.append(inlineWords(value, size: InlineFace.body.size, strong: false, color: color))
            out.append(line)
            style = paragraphStyle(indent: indent + CGFloat(depth) * 18, spacing: 4)
        case let .code(_, code):
            out.append(NSAttributedString(string: code, attributes: [
                .font: scaledFont("GeistMono-Regular", MousseTypeSpecs.code.size), .foregroundColor: UIColor(MousseColor.text),
                .backgroundColor: UIColor(MousseColor.sunken),
            ]))
            style = paragraphStyle(indent: indent, spacing: 0)
        case let .quote(value):
            let quoted = NSMutableAttributedString()
            appendBlocks(MarkdownCache.parse(value), to: quoted, color: UIColor(MousseColor.textSecondary), indent: indent + 14)
            out.append(quoted)
            continue
        case let .table(header, rows):
            let lines = ([header] + rows).map { $0.map { MarkdownCache.inline($0).text }.joined(separator: "\t") }
            out.append(NSAttributedString(string: lines.joined(separator: "\n"), attributes: [
                .font: scaledFont("Geist-Regular", InlineFace.tableCell.size), .foregroundColor: color,
            ]))
            style = paragraphStyle(indent: indent, spacing: 0)
        case .rule:
            out.append(NSAttributedString(string: "———", attributes: [
                .font: scaledFont("Geist-Regular", InlineFace.body.size), .foregroundColor: UIColor(MousseColor.textMuted),
            ]))
        }
        out.addAttribute(.paragraphStyle, value: style, range: NSRange(location: start, length: out.length - start))
    }
}

/// A reply's words for Select text: its Markdown drawn as styled text (headings, lists, code, quotes, tables), so the
/// handles run across all of it.
func selectableWords(markdown text: String) -> NSAttributedString {
    let out = NSMutableAttributedString()
    appendBlocks(MarkdownCache.parse(text), to: out, color: UIColor(MousseColor.textReply), indent: 0)
    return out
}

/// A sent message's words for Select text: a reply's quote muted, the rest as typed.
func selectableWords(parts: [MobileTextPart]) -> NSAttributedString {
    let out = NSMutableAttributedString()
    for part in parts {
        if out.length > 0 { out.append(paragraphBreak()) }
        let start = out.length
        out.append(NSAttributedString(string: part.text, attributes: [
            .font: part.quote ? scaledFont("Geist-Regular", MousseTypeSpecs.footnote.size, .footnote)
                : scaledFont("Geist-Regular", MousseTypeSpecs.body.size),
            .foregroundColor: UIColor(part.quote ? MousseColor.textSecondary : MousseColor.text),
        ]))
        out.addAttribute(.paragraphStyle, value: paragraphStyle(spacing: 6), range: NSRange(location: start, length: out.length - start))
    }
    return out
}
