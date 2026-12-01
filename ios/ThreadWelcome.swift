import SwiftUI

/// The draft's length, told by the composer as it changes. Only the empty thread's mark watches it, so typing never
/// makes the thread screen work out its body again.
final class DraftLength: ObservableObject {
    @Published private(set) var count = 0

    func update(_ count: Int) {
        if count != self.count { self.count = count }
    }
}

/// A new thread before its first message, as desktop's: the animated Mousse mark (it fills as the draft grows), desktop's
/// welcome line for the time of day (one per thread), and the thread's model, effort and access right there, so it can be
/// set up before anything is sent. Once the thread has messages these live in the title bar's controls.
struct ThreadWelcome: View {
    let thread: String
    let draft: DraftLength
    let settings: ThreadSettings?
    let state: MobileConversation
    var enabled = true
    /// Picked once per thread, for the hour it was opened in.
    @State private var line: String

    init(thread: String, draft: DraftLength, settings: ThreadSettings?, state: MobileConversation, enabled: Bool = true) {
        self.thread = thread
        self.draft = draft
        self.settings = settings
        self.state = state
        self.enabled = enabled
        _line = State(initialValue: welcomeLine(hour: UInt8(Calendar.current.component(.hour, from: Date())), seed: thread))
    }

    var body: some View {
        GeometryReader { proxy in
            ScrollView {
                VStack(spacing: 0) {
                    WelcomeMark(draft: draft)
                    Text(line)
                        .font(.mousse(MousseTypeSpec(size: 24, weight: 600, lineHeight: 30, tracking: -0.3), relativeTo: .title2))
                        .foregroundStyle(MousseColor.text)
                        .multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.top, 20)
                        .accessibilityAddTraits(.isHeader)
                    if let settings {
                        ThreadSettingsSections(settings: settings, state: state, enabled: enabled, listHeight: 280)
                            .padding(.vertical, MousseTokens.space1)
                            .frame(maxWidth: 460)
                            .lit(RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous))
                            .padding(.top, MousseTokens.space5)
                    }
                }
                .frame(maxWidth: .infinity)
                .padding(.horizontal, MousseTokens.space4)
                .padding(.vertical, MousseTokens.space5)
                .frame(minHeight: proxy.size.height)
            }
        }
        .background(MousseColor.canvas)
    }
}

/// The mark, filling with the draft: a full glass at `fullGlassCharacters`.
private struct WelcomeMark: View {
    @ObservedObject var draft: DraftLength

    var body: some View {
        AnimatedMousseMark(fill: min(1, CGFloat(draft.count) / CGFloat(fullGlassCharacters)), size: 76)
    }
}
