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
                Color(red: 27 / 255.0, green: 28 / 255.0, blue: 35 / 255.0)
                    .ignoresSafeArea()
                switch engines {
                case .success(let engines):
                    ComputerListsView(sessions: engines.sessions, pairing: engines.pairing)
                        .modifier(SessionSignals(sessions: engines.sessions))
                case .failure:
                    Text("Couldn’t open this device’s key")
                }
            }
            .preferredColorScheme(.dark)
            .tint(Color(red: 197 / 255.0, green: 167 / 255.0, blue: 217 / 255.0))
        }
    }
}
