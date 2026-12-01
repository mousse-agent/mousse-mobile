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
        VStack(alignment: .leading, spacing: 0) {
            GroupCard {
                Button { asking = true } label: {
                    HStack(spacing: MousseTokens.space3) {
                        IconTile(icon: MousseIcons.trash, color: MousseColor.danger)
                        Text("Forget computer").font(MousseType.rowTitle).foregroundStyle(MousseColor.danger).lineLimit(2)
                        Spacer(minLength: 0)
                    }
                    .padding(.horizontal, MousseTokens.space4).padding(.vertical, 12)
                    .frame(minHeight: 64)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
            if let failure {
                Text(failure).font(MousseType.callout).foregroundStyle(MousseColor.danger)
                    .padding(.horizontal, MousseTokens.space1).padding(.vertical, MousseTokens.space3)
            }
        }
        .confirmationDialog("Forget \(computer.name)?", isPresented: $asking, titleVisibility: .visible) {
            Button("Forget", role: .destructive) { forget() }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("This phone deletes its pairing with \(computer.name) and what it keeps for it, including unsent messages. To use it again, pair again.")
        }
    }

    private func forget() {
        do {
            try sessions.forget(computer: computer.identity)
            UserDefaults.standard.removeObject(forKey: "phone-model-recents." + computer.identity)
            threadPictures.removeAllObjects()
            // The kept copies are named by a hash, so all go: they are only a cache.
            mediaCacheClear()
            done()
        } catch {
            failure = "Couldn’t forget this computer."
        }
    }
}
