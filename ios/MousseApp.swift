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
                ComputerListsView(sessions: engines.sessions, pairing: engines.pairing)
                    .modifier(SessionSignals(sessions: engines.sessions))
            case .failure:
                StateView(icon: MousseIcons.alert, title: "Couldn’t open this device’s key", tone: .danger)
            }
        }
        .tint(MousseColor.accentText)
    }
}
