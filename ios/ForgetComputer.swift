import SwiftUI

/// "Forget computer" with a confirmation. It deletes only this computer's pairing
/// and what the phone keeps for it. The phone's key stays for its other pairings.
struct ForgetComputerButton: View {
    let sessions: MobileSessions
    let computer: ComputerStatus
    var done: () -> Void = {}
    @State private var asking = false
    @State private var failure: String?

    var body: some View {
        Button("Forget computer", role: .destructive) { asking = true }
            .confirmationDialog("Forget \(computer.name)?", isPresented: $asking, titleVisibility: .visible) {
                Button("Forget", role: .destructive) { forget() }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("This phone deletes its pairing with \(computer.name) and what it keeps for it, including unsent messages. To use it again, pair again.")
            }
        if let failure { Text(failure).foregroundStyle(.secondary) }
    }

    private func forget() {
        do {
            try sessions.forget(computer: computer.identity)
            UserDefaults.standard.removeObject(forKey: "phone-model-recents." + computer.identity)
            threadPictures.removeAllObjects()
            done()
        } catch {
            failure = "Couldn’t forget this computer."
        }
    }
}
