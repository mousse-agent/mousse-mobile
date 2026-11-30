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

    var body: some Scene {
        WindowGroup {
            ZStack {
                MousseTokens.canvas
                    .ignoresSafeArea()
                switch engines {
                case .success(let engines):
                    ComputerListsView(sessions: engines.sessions, pairing: engines.pairing)
                        .modifier(SessionSignals(sessions: engines.sessions))
                case .failure:
                    Text("Couldn’t open this device’s key")
                }
            }
            .tint(MousseTokens.accent)
        }
    }
}
