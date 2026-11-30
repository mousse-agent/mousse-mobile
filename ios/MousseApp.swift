import SwiftUI

@main
struct MousseApp: App {
    private let protocolVersion = engineProtocol()

    private let identity = Result { try openMobileIdentity() }

    var body: some Scene {
        WindowGroup {
            ZStack {
                Color(red: 27 / 255.0, green: 28 / 255.0, blue: 35 / 255.0)
                    .ignoresSafeArea()
                VStack(spacing: 8) {
                    Text("Mousse")
                        .font(.largeTitle.weight(.semibold))
                        .foregroundColor(Color(red: 197 / 255.0, green: 167 / 255.0, blue: 217 / 255.0))
                        .accessibilityAddTraits(.isHeader)
                    Text("engine protocol \(protocolVersion)")
                        .font(.subheadline.monospacedDigit())
                        .foregroundColor(.white.opacity(0.68))
                        .accessibilityIdentifier("engine-protocol")
                    if case .failure = identity {
                        Text("Couldn’t open this device’s key")
                            .font(.subheadline)
                            .foregroundColor(.white)
                    }
                }
                .multilineTextAlignment(.center)
                .padding(24)
            }
            .preferredColorScheme(.dark)
        }
    }
}
