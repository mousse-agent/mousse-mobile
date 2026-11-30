import Network
import SwiftUI

struct SessionSignals: ViewModifier {
    @Environment(\.scenePhase) private var phase
    let sessions: MobileSessions

    func body(content: Content) -> some View {
        content
            .onAppear { setPhase(phase) }
            .onChange(of: phase) { setPhase($0) }
            .onDisappear { try? sessions.setForeground(foreground: false) }
            .task {
                let monitor = NWPathMonitor()
                defer { monitor.cancel() }
                let changes = AsyncStream<Void>(bufferingPolicy: .bufferingNewest(1)) { continuation in
                    monitor.pathUpdateHandler = { _ in continuation.yield(()) }
                    monitor.start(queue: DispatchQueue(label: "work.mousse.mobile.paths"))
                }
                for await _ in changes {
                    guard !Task.isCancelled else { return }
                    sessions.networkChanged()
                }
            }
    }

    private func setPhase(_ phase: ScenePhase) {
        try? sessions.setForeground(foreground: phase == .active)
    }
}
