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
        return Engines(
            pairing: try MobilePairing(identity: identity),
            sessions: try MobileSessions(identity: identity, deviceName: UIDevice.current.name)
        )
    }

    init() {
        Speed.processStarted()
        MousseStyle.applyChrome()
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
    @State private var showingPairing = false
    @State private var invitation: URL?

    init(sessions: MobileSessions, pairing: MobilePairing, start: HomeStart = HomeStart()) {
        self.sessions = sessions
        self.pairing = pairing
        self.start = start
        _paired = State(initialValue: !sessions.statuses().computers.isEmpty)
    }

    var body: some View {
        Group {
            if paired {
                HomeView(sessions: sessions, pair: pair, start: start)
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
                statuses = await sessions.nextStatuses(afterRevision: statuses.revision)
            }
        }
        .onOpenURL { url in
            guard url.scheme?.lowercased() == "mousse", url.host?.lowercased() == "pair" else { return }
            invitation = url
            if paired { showingPairing = true }
        }
        .sheet(isPresented: $showingPairing) {
            NavigationView {
                PairingView(engine: pairing, invitationURL: invitation)
                    .toolbar {
                        ToolbarItem(placement: .navigationBarLeading) {
                            IconButton(icon: MousseIcons.close, label: "Done", color: MousseColor.text) { showingPairing = false }
                        }
                    }
                    .navigationBarTitleDisplayMode(.inline)
            }
            .navigationViewStyle(.stack)
        }
    }

    private func pair() {
        invitation = nil
        showingPairing = true
    }
}
