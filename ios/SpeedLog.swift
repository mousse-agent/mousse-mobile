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
    @State private var path = ""
    @State private var report = ""

    var body: some View {
        NavigationView {
            ScrollView([.vertical, .horizontal]) {
                VStack(alignment: .leading, spacing: MousseTokens.space3) {
                    Text(path).font(MousseType.callout).foregroundStyle(MousseColor.text)
                    CopyButton("Copy speed log") { "\(path)\n\(report)" }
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

    private func refresh() {
        let link = sessions.connections().first { $0.identity == computer }
        var text: String
        switch link?.path {
        case .direct?: text = "Direct"
        case .relay?: text = link?.directFailed == true ? "Relay (no direct route answered)" : "Relay"
        case nil: text = "Not connected"
        }
        if let ms = link?.connectMs { text += " · connected in \(ms) ms" }
        path = text
        report = perfReport()
    }
}
