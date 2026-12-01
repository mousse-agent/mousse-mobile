import SwiftUI
import WebKit

/// The tallest an applet shows in a message; a taller one scrolls inside, or opens full screen.
private let inlineMax: CGFloat = 480
/// Its height before its page first says how tall it is.
private let firstHeight: CGFloat = 96

/// The phone's look, as an applet gets it: light or dark, Reduce Motion, text size and colours.
func appletAppearance(dark: Bool, reduceMotion: Bool) -> MobileAppletAppearance {
    let traits = UITraitCollection(userInterfaceStyle: dark ? .dark : .light)
    func argb(_ color: Color) -> UInt32 {
        var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
        UIColor(color).resolvedColor(with: traits).getRed(&r, green: &g, blue: &b, alpha: &a)
        func byte(_ value: CGFloat) -> UInt32 { UInt32(max(0, min(255, (value * 255).rounded()))) }
        return byte(a) << 24 | byte(r) << 16 | byte(g) << 8 | byte(b)
    }
    return MobileAppletAppearance(
        dark: dark,
        reducedMotion: reduceMotion,
        fontSize: Float(UIFontMetrics(forTextStyle: .callout).scaledValue(for: MousseTypeSpecs.callout.size)),
        colors: MobileAppletColors(
            canvas: argb(MousseColor.canvas), raised: argb(MousseColor.raised), elevated: argb(MousseColor.elevated),
            sunken: argb(MousseColor.sunken), text: argb(MousseColor.text), textSecondary: argb(MousseColor.textSecondary),
            textMuted: argb(MousseColor.textMuted), line: argb(MousseColor.line), lineStrong: argb(MousseColor.lineStrong),
            accent: argb(MousseColor.accent), accentPale: argb(MousseColor.accentPale), accentDeep: argb(MousseColor.accentDeep),
            onAccent: argb(MousseColor.onAccent), success: argb(MousseColor.success), warning: argb(MousseColor.warning),
            danger: argb(MousseColor.danger), running: argb(MousseColor.running)))
}

/// A message's applets, each in its own locked-down page.
struct MessageApplets: View {
    let applets: [MobileAppletRef]
    let host: MobileApplets?
    let message: String

    var body: some View {
        if !applets.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                ForEach(applets, id: \.revisionId) { applet in
                    AppletCard(applet: applet, host: host, message: message)
                        .id("\(applet.appletId)/\(applet.revisionId)")
                }
            }
        }
    }
}

private struct AppletCard: View {
    let applet: MobileAppletRef
    let host: MobileApplets?
    let message: String
    @Environment(\.colorScheme) private var scheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var page: MobileAppletPage?

    var body: some View {
        ShowCardPanel {
            if let page, let html = page.html {
                AppletPage(applet: applet, host: host, message: message, html: html, fromCopy: page.fromCopy)
            } else {
                AppletTitle(title: applet.title, onFull: nil)
                if let page {
                    Text("Open it on your computer").font(MousseType.callout).foregroundStyle(MousseColor.text)
                    Text(page.reason ?? "This phone can’t show it.").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                } else {
                    Spinner().frame(maxWidth: .infinity).frame(height: firstHeight)
                }
            }
        }
        .task {
            guard page == nil else { return }
            let appearance = appletAppearance(dark: scheme == .dark, reduceMotion: reduceMotion)
            if let host {
                page = await host.open(message: message, applet: applet, appearance: appearance)
            } else {
                page = MobileAppletPage(html: nil, reason: nil, fromCopy: false)
            }
        }
    }
}

private struct AppletTitle: View {
    let title: String
    let onFull: (() -> Void)?

    var body: some View {
        HStack {
            Text(title.isEmpty ? "Applet" : title).font(MousseType.subhead.weight(.semibold)).foregroundStyle(MousseColor.text)
                .frame(maxWidth: .infinity, alignment: .leading)
            if let onFull {
                Button("Full screen", action: onFull).buttonStyle(MousseButtonStyle(kind: .quiet))
            }
        }
    }
}

private struct AppletPage: View {
    let applet: MobileAppletRef
    let host: MobileApplets?
    let message: String
    let fromCopy: Bool
    @StateObject private var page: AppletPageModel
    @State private var full = false
    @Environment(\.colorScheme) private var scheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    init(applet: MobileAppletRef, host: MobileApplets?, message: String, html: String, fromCopy: Bool) {
        self.applet = applet
        self.host = host
        self.message = message
        self.fromCopy = fromCopy
        _page = StateObject(wrappedValue: AppletPageModel(html: html))
    }

    var body: some View {
        let height = min(page.height ?? firstHeight, inlineMax)
        AppletTitle(title: applet.title) { full = true }
        Group {
            if full {
                Color.clear
            } else {
                AppletWebView(web: page.web).accessibilityLabel(applet.title)
            }
        }
        .frame(maxWidth: .infinity)
        .frame(height: height)
        .onAppear { page.saver = fromCopy ? nil : saver() }
        // A theme change reaches the running page, so what the person did in it stays.
        .onChange(of: scheme) { page.restyle(appletAppearance(dark: $0 == .dark, reduceMotion: reduceMotion)) }
        .onChange(of: reduceMotion) { page.restyle(appletAppearance(dark: scheme == .dark, reduceMotion: $0)) }
        .fullScreenCover(isPresented: $full) {
            VStack(spacing: 0) {
                HStack {
                    Text(applet.title.isEmpty ? "Applet" : applet.title).font(MousseType.headline).foregroundStyle(MousseColor.text)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    IconButton(icon: MousseIcons.close, label: "Close") { full = false }
                }
                .padding(.leading, MousseTokens.space4)
                AppletWebView(web: page.web).padding(.horizontal, MousseTokens.space4)
            }
            .background(MousseColor.canvas.ignoresSafeArea())
        }
        if fromCopy {
            Text("Shown from this phone’s copy. Changes aren’t saved until your computer is back.")
                .font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
        }
        if let words = page.offered {
            HStack {
                Text("It suggests: “\(words)”").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                CopyButton(text: words)
            }
        }
        if let problem = page.problem {
            Text("It hit a problem: \(problem)").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
        }
        if let note = page.saveNote {
            Text(note).font(MousseType.footnote).foregroundStyle(MousseColor.danger)
        }
    }

    private func saver() -> ((String) async -> String?)? {
        guard let host else { return nil }
        let message = message, applet = applet
        return { await host.saveState(message: message, applet: applet, stateJson: $0) }
    }
}

/// Shows the page's one web view, here or full screen; it moves between them, so what was done in it stays.
private struct AppletWebView: UIViewRepresentable {
    let web: WKWebView

    func makeUIView(context: Context) -> UIView {
        let box = UIView()
        box.backgroundColor = .clear
        return box
    }

    func updateUIView(_ box: UIView, context: Context) {
        guard web.superview !== box else { return }
        web.removeFromSuperview()
        web.frame = box.bounds
        web.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        box.addSubview(web)
    }
}

/// One applet page: its web view and what the page reported. Saves wait for the page to settle, then go out once.
@MainActor
final class AppletPageModel: ObservableObject {
    @Published var height: CGFloat?
    @Published var problem: String?
    @Published var offered: String?
    @Published var saveNote: String?
    let web: WKWebView
    var saver: ((String) async -> String?)?
    private var waiting: Task<Void, Never>?
    private let guardian = AppletGuard()

    init(html: String) {
        web = guardian.webView()
        guardian.report = { [weak self] event in Task { @MainActor in self?.take(event) } }
        guardian.load(html, into: web)
    }

    func restyle(_ appearance: MobileAppletAppearance) {
        web.evaluateJavaScript(mobileAppletAppearanceScript(appearance: appearance))
    }

    private func take(_ event: MobileAppletEvent) {
        switch event {
        case let .resize(height): self.height = CGFloat(height)
        case let .error(message): problem = message
        case let .input(text): offered = text
        case let .state(json):
            guard let saver else { return }
            waiting?.cancel()
            waiting = Task { @MainActor [weak self] in
                try? await Task.sleep(nanoseconds: 800_000_000)
                guard !Task.isCancelled else { return }
                // Once started, a save isn't cancelled: it goes out once.
                let note = await Task.detached { await saver(json) }.value
                self?.saveNote = note
            }
        case .ready: break
        }
    }
}

/**
 A web view for one applet page: its script runs, nothing else does. No network (a rule list blocks every load and the
 page's policy allows none), no files, storage, windows, location, camera or navigation; the only way out is the page's
 reports through `mousseApplet`, each checked by the core.
 */
private final class AppletGuard: NSObject, WKNavigationDelegate, WKUIDelegate, WKScriptMessageHandler {
    var report: ((MobileAppletEvent) -> Void)?
    private var started = false
    private static var rules: WKContentRuleList?

    func webView() -> WKWebView {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.defaultWebpagePreferences.allowsContentJavaScript = true
        config.preferences.javaScriptCanOpenWindowsAutomatically = false
        config.allowsInlineMediaPlayback = false
        config.mediaTypesRequiringUserActionForPlayback = .all
        config.dataDetectorTypes = []
        config.userContentController.add(Weak(self), name: "mousseApplet")
        let web = WKWebView(frame: .zero, configuration: config)
        web.isOpaque = false
        web.backgroundColor = .clear
        web.scrollView.backgroundColor = .clear
        web.scrollView.showsVerticalScrollIndicator = false
        web.allowsLinkPreview = false
        web.navigationDelegate = self
        web.uiDelegate = self
        return web
    }

    func load(_ html: String, into web: WKWebView) {
        let go = { [weak web] in _ = web?.loadHTMLString(html, baseURL: nil) }
        if let rules = Self.rules {
            web.configuration.userContentController.add(rules)
            go()
            return
        }
        // Every load from a network or a file; the page itself (about:blank) and its data: pictures aren't one.
        let blockAll = #"[{"trigger":{"url-filter":"^(https?|wss?|ftp)://"},"action":{"type":"block"}},{"trigger":{"url-filter":"^file:"},"action":{"type":"block"}}]"#
        WKContentRuleListStore.default().compileContentRuleList(forIdentifier: "mousse-applet-offline", encodedContentRuleList: blockAll) { list, _ in
            DispatchQueue.main.async {
                if let list {
                    Self.rules = list
                    web.configuration.userContentController.add(list)
                }
                go()
            }
        }
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        // The page itself loads once; nothing navigates after it, in it or in a frame.
        let first = !started && action.targetFrame?.isMainFrame == true && action.request.url?.absoluteString == "about:blank"
        if first { started = true }
        decisionHandler(first ? .allow : .cancel)
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        report?(.error(message: "The applet stopped."))
    }

    func webView(_ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for action: WKNavigationAction,
                 windowFeatures: WKWindowFeatures) -> WKWebView? { nil }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard message.frameInfo.isMainFrame, let raw = message.body as? String,
              let event = mobileAppletEvent(raw: raw) else { return }
        report?(event)
    }

    /// The content controller keeps its handlers; this keeps the guard from keeping itself.
    private final class Weak: NSObject, WKScriptMessageHandler {
        weak var target: WKScriptMessageHandler?
        init(_ target: WKScriptMessageHandler) { self.target = target }
        func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
            target?.userContentController(controller, didReceive: message)
        }
    }
}
