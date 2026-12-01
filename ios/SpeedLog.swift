import SwiftUI
import UIKit

/// The app's own timing marks. The core times connecting and each screen's reads; the
/// app adds cold start, from the app starting to home showing threads.
enum Speed {
    private static var coldStart: UInt64?

    static func processStarted() {
        if coldStart == nil {
            coldStart = perfBegin(action: "cold start", key: "", agoMs: 0)
        }
    }

    static func coldStartMark(_ name: String, last: Bool = false) {
        guard let span = coldStart else { return }
        perfMark(span: span, name: name)
        if last {
            perfEnd(span: span)
            coldStart = nil
        }
    }
}

/// How this phone reaches the computer, and the speed log, with a copy button.
struct ConnectionAndSpeed: View {
    let sessions: MobileSessions
    let computer: ComputerStatus
    @State private var open = false

    var body: some View {
        GroupCard {
            Button { open = true } label: {
                HStack(spacing: MousseTokens.space3) {
                    IconTile(icon: MousseIcons.link)
                    Text("Connection and speed").font(MousseType.rowTitle).foregroundStyle(MousseColor.text).lineLimit(2)
                    Spacer(minLength: 0)
                    Chevron()
                }
                .padding(.horizontal, MousseTokens.space4).padding(.vertical, 12)
                .frame(minHeight: 64)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
        }
        .sheet(isPresented: $open) {
            SpeedLogSheet(sessions: sessions, computer: computer.identity)
        }
    }
}

private struct SpeedLogSheet: View {
    let sessions: MobileSessions
    let computer: String
    @State private var lines: [String] = []
    @State private var problem: MobileDirectProblem?
    @State private var relayed = false
    @State private var report = ""

    var body: some View {
        NavigationView {
            ScrollView([.vertical, .horizontal]) {
                VStack(alignment: .leading, spacing: MousseTokens.space3) {
                    if let path = lines.first {
                        Text(path).font(MousseType.callout).foregroundStyle(MousseColor.text)
                    }
                    ForEach(Array(lines.dropFirst().enumerated()), id: \.offset) { _, line in
                        Text(line).font(MousseType.subhead).foregroundStyle(MousseColor.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    if relayed { lookButton }
                    CopyButton("Copy speed log") { (lines + [report]).joined(separator: "\n") }
                    Text(report)
                        .font(.system(.footnote, design: .monospaced))
                        .foregroundStyle(MousseColor.textSecondary)
                        .textSelection(.enabled)
                }
                .padding(MousseTokens.space4)
            }
            .navigationTitle("Connection and speed")
            .navigationBarTitleDisplayMode(.inline)
        }
        .task {
            while !Task.isCancelled {
                refresh()
                try? await Task.sleep(nanoseconds: 1_000_000_000)
            }
        }
    }

    /// Asks for Local Network access here, where the reason shows, rather than at launch.
    @ViewBuilder private var lookButton: some View {
        switch problem {
        case .permissionNeeded?:
            Button("Allow Local Network access") {
                LanBrowser.asked = true
                sessions.lookForDirect()
            }
            .buttonStyle(MousseButtonStyle(kind: .primary, full: true))
        case .permissionDenied?:
            Button("Open Settings") {
                if let url = URL(string: UIApplication.openSettingsURLString) { UIApplication.shared.open(url) }
            }
            .buttonStyle(MousseButtonStyle(full: true))
        default:
            Button("Look for it on this network") { sessions.lookForDirect() }
                .buttonStyle(MousseButtonStyle(full: true))
        }
    }

    private func refresh() {
        let link = sessions.connections().first { $0.identity == computer }
        lines = connectionLines(link)
        problem = link?.directProblem
        relayed = link?.path == .relay
        report = perfReport()
    }
}

/// The path (with the connect time), when and why it last changed, and on the relay why it is not direct.
func connectionLines(_ link: MobileConnectionInfo?) -> [String] {
    var path: String
    switch link?.path {
    case .direct?:
        switch link?.directKind {
        case .sameNetwork?: path = "Direct (same Wi-Fi)"
        case .tailnet?: path = "Direct (Tailscale)"
        case .internet?: path = "Direct (internet)"
        case .tunnel?: path = "Direct (tunnel)"
        case nil: path = "Direct"
        }
    case .relay?: path = "Relay"
    case nil: path = "Not connected"
    }
    if let ms = link?.connectMs { path += " · connected in \(ms) ms" }
    var lines = [path]
    if let at = link?.changedAtMs, let change = link?.change {
        let time = DateFormatter.localizedString(
            from: Date(timeIntervalSince1970: Double(at) / 1000), dateStyle: .none, timeStyle: .medium)
        let why: String
        switch change {
        case .connected: why = "connected"
        case .networkChanged: why = "connected after the network changed"
        case .foundDirect: why = "moved off the relay: found the computer directly"
        case .directLost: why = "back on the relay: the direct path ended"
        }
        lines.append("Since \(time), \(why)")
    }
    if link?.path == .relay {
        let why: String
        switch link?.directProblem {
        case .looking?, nil: why = "looking for it on this network…"
        case .noAddress?:
            why = "not found on this network. On the computer, turn on Settings › Reach › Same Wi-Fi or network."
        case .noLocalNetwork?: why = "this phone is not on Wi-Fi."
        case .permissionNeeded?: why = "Mousse needs Local Network access to find the computer on this Wi-Fi."
        case .permissionDenied?:
            why = "Local Network access is off for Mousse. Turn it on in Settings › Privacy & Security › Local Network."
        case .noAnswer?:
            why = "found, but it did not answer. Let Mousse through the computer's firewall (a private network), "
                + "and check that this Wi-Fi lets devices reach each other."
        case .relayFaster?: why = "a direct path answered, but the relay is faster."
        case .unstable?: why = "the direct path kept dropping. Trying again later."
        }
        lines.append("Direct: " + why)
    }
    return lines
}
