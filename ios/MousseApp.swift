import SwiftUI

@main
struct MousseApp: App {
    private let pairing = Result { try MobilePairing(identity: openMobileIdentity()) }

    var body: some Scene {
        WindowGroup {
            ZStack {
                Color(red: 27 / 255.0, green: 28 / 255.0, blue: 35 / 255.0)
                    .ignoresSafeArea()
                switch pairing {
                case .success(let engine):
                    PairingView(engine: engine)
                case .failure:
                    Text("Couldn’t open this device’s key")
                }
            }
            .preferredColorScheme(.dark)
            .tint(Color(red: 197 / 255.0, green: 167 / 255.0, blue: 217 / 255.0))
        }
    }
}
