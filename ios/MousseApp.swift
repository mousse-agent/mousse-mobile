// The UI library, for every file of the app.
@_exported import MousseUI
import SwiftUI

@main
struct MousseApp: App {
    private struct Engines {
        let pairing: MobilePairing
        let sessions: MobileSessions
    }

    private let engines = Result {
        let identity = try openMobileIdentity()
        let sessions = try MobileSessions(identity: identity, deviceName: UIDevice.current.name)
        sessions.setLocalNetworkBrowser(browser: LanBrowser.shared)
        return Engines(pairing: try MobilePairing(identity: identity), sessions: sessions)
    }

    init() {
        Speed.processStarted()
        MousseStyle.applyChrome()
        // Copies of pictures and files from the computers, bounded by the core (count and size).
        if let caches = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first {
            mediaCacheOpen(dir: caches.appendingPathComponent("media", isDirectory: true).path)
        }
    }

    var body: some Scene {
        WindowGroup {
            #if MOUSSE_DEMO
            // Debug-only fixture mode for the agent UI loop (docs/agent-ui-loop.md).
            if let demo = DemoRoot.launched() { demo } else { app }
            #else
            app
            #endif
        }
    }

    private var app: some View {
        ZStack {
            MousseColor.canvas
                .ignoresSafeArea()
            switch engines {
            case .success(let engines):
                AppRoot(sessions: engines.sessions, pairing: engines.pairing)
                    .modifier(SessionSignals(sessions: engines.sessions))
            case .failure:
                StateView(icon: MousseIcons.alert, title: "Couldn’t open this device’s key", tone: .danger)
            }
        }
        .tint(MousseColor.accentText)
    }
}

/// The app once its engines are open. First run, with nothing paired, starts at pairing; after that the home is the
/// start, and pairing another computer opens over it.
struct AppRoot: View {
    let sessions: MobileSessions
    let pairing: MobilePairing
    var start = HomeStart()
    @State private var paired: Bool
    /// Pairing another computer, over the home, with the link that opened it if any.
    @State private var pairingSheet: PairingSheet?
    /// The link for first-run pairing.
    @State private var invitation: URL?

    private struct PairingSheet: Identifiable {
        let id = UUID()
        let invitation: URL?
    }

    init(sessions: MobileSessions, pairing: MobilePairing, start: HomeStart = HomeStart()) {
        self.sessions = sessions
        self.pairing = pairing
        self.start = start
        // The core tells which computers are paired only once it reconciles, and that ran later, from SessionSignals:
        // the first frames showed first-run pairing, and a pairing link that opened the app then was lost when the home
        // replaced it. As Android's onStart, the sessions start before the first frame, in the background only
        // reconciled. With nothing paired the core publishes nothing, which reads as not paired too.
        if UIApplication.shared.applicationState == .background {
            try? sessions.peersChanged()
        } else {
            try? sessions.setForeground(foreground: true)
        }
        _paired = State(initialValue: !sessions.statuses().computers.isEmpty)
    }

    var body: some View {
        Group {
            if paired {
                HomeView(sessions: sessions, pair: pair, start: start) { pairingSheet = PairingSheet(invitation: $0) }
            } else {
                NavigationView {
                    PairingView(engine: pairing, invitationURL: invitation)
                        .navigationBarTitleDisplayMode(.inline)
                }
                .navigationViewStyle(.stack)
                .id(invitation)
            }
        }
        .task {
            var statuses = sessions.statuses()
            while !Task.isCancelled {
                paired = !statuses.computers.isEmpty
                // A first-run link is used up once a computer is paired; forgetting the last one later starts clean.
                if paired { invitation = nil }
                statuses = await sessions.nextStatuses(afterRevision: statuses.revision)
            }
        }
        // A `mousse://` link from outside the app (a browser, notes, another chat), also from a cold start. A pairing
        // link opens pairing, which asks before anything is joined. A thread or bot link waits in LinkInbox until the
        // home is up, then opens there; anything the core doesn't read as a Mousse address is dropped. A link only
        // navigates.
        .onOpenURL { url in
            guard url.scheme?.lowercased() == "mousse", let link = parseMousseLink(href: url.absoluteString) else { return }
            switch link.kind {
            case .pair:
                guard let checked = URL(string: link.href) else { return }
                if paired { pairingSheet = PairingSheet(invitation: checked) } else { invitation = checked }
            case .thread, .bot:
                // Kept while pairing finishes, as on Android; LinkInbox drops it if the home doesn't take it soon.
                LinkInbox.shared.post(link)
            case .other:
                break
            }
        }
        // The sheet carries its link: a sheet built from isPresented kept the link it had when the body last ran, and
        // the body doesn't read the link while paired, so a link that opened it was dropped.
        .sheet(item: $pairingSheet) { sheet in
            NavigationView {
                PairingView(engine: pairing, invitationURL: sheet.invitation)
                    .toolbar {
                        ToolbarItem(placement: .navigationBarLeading) {
                            IconButton(icon: MousseIcons.close, label: "Done", color: MousseColor.text) { pairingSheet = nil }
                        }
                    }
                    .navigationBarTitleDisplayMode(.inline)
            }
            .navigationViewStyle(.stack)
        }
    }

    private func pair() {
        pairingSheet = PairingSheet(invitation: nil)
    }
}
