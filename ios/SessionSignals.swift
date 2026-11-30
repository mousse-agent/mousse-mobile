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

    /// As Android's onStart and onStop: the sessions run while the app shows, active or inactive (launching, under
    /// Control Center or a call), and stop in the background. AppRoot starts them before the first frame, so an
    /// inactive launch must not stop them again.
    private func setPhase(_ phase: ScenePhase) {
        switch phase {
        case .active: try? sessions.setForeground(foreground: true)
        case .background: try? sessions.setForeground(foreground: false)
        default: break
        }
    }
}
