import SwiftUI

/**
 * Usage at a glance: how much is left of each provider's limits and when they reset, the tightest first, from the bots
 * each connected computer shares with this phone (the only usage a computer tells a phone today). Each computer's own
 * reading is a quiet line under its provider.
 */
struct UsageView: View {
    @ObservedObject var model: HomeModel
    @State private var usage: MobileUsageView?
    @State private var loaded = false

    var body: some View {
        let online = model.view.computers.filter { $0.kind == .online }.count
        let several = model.view.computers.count > 1
        EveryNow { now in
            List {
                if let usage {
                    if usage.providers.isEmpty {
                        BrandEmpty(title: "No usage to show yet",
                                   message: "Limits show here from the bots your computers share with this phone.")
                            .homeRow()
                    }
                    ForEach(usage.providers, id: \.provider) { provider in
                        ProviderCard(provider: provider, now: now, several: several)
                            .padding(.horizontal, MousseTokens.space4).padding(.vertical, 6)
                            .homeRow()
                    }
                    if !usage.providers.isEmpty {
                        Text("From the bots each computer shares with this phone.").font(MousseType.footnote)
                            .foregroundStyle(MousseColor.textMuted)
                            .padding(.horizontal, MousseTokens.space5).padding(.vertical, MousseTokens.space3)
                            .homeRow()
                    }
                    if !usage.silent.isEmpty {
                        Text("Nothing from \(usage.silent.joined(separator: ", "))").font(MousseType.footnote)
                            .foregroundStyle(MousseColor.textMuted)
                            .padding(.horizontal, MousseTokens.space5)
                            .homeRow()
                    }
                } else {
                    SkeletonRows(count: 3, leading: false).padding(.horizontal, MousseTokens.space4).homeRow()
                }
            }
            .listStyle(.plain)
            .mousseList()
            .environment(\.defaultMinListRowHeight, 1)
            .padding(.top, MousseTokens.space2)
            .refreshable { await read() }
        }
        .onAppear {
            if !loaded, usage == nil { usage = model.home.savedUsage() }
        }
        .task(id: online) { await read() }
    }

    private func read() async {
        let home = model.home
        let fresh = await home.usage()
        guard !Task.isCancelled else { return }
        usage = fresh
        loaded = true
    }
}

private struct ProviderCard: View {
    let provider: MobileUsageProvider
    let now: Int64
    let several: Bool

    var body: some View {
        let newest = provider.readings.first
        GroupCard {
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: MousseTokens.space2) {
                    IconView(icon: providerIcon(provider.provider), size: 20, color: MousseColor.text)
                    Text(provider.name).font(MousseType.headline).foregroundStyle(MousseColor.text)
                    Spacer(minLength: MousseTokens.space2)
                    if let tightest = provider.tightest {
                        Text("\(Int(tightest.left.rounded()))% left")
                            .font(.mousse(MousseTypeSpec(size: 14, weight: 600, lineHeight: 19, tracking: 0), relativeTo: .subheadline))
                            .foregroundStyle(shareInk(tightest.left))
                    }
                }
                .accessibilityElement(children: .combine)
                .padding(.bottom, MousseTokens.space3)
                if let newest {
                    ForEach(Array(newest.usage.limits.enumerated()), id: \.offset) { _, limit in
                        LimitRow(limit: limit, now: now).padding(.bottom, MousseTokens.space3)
                    }
                    if let left = newest.usage.budgetLeft {
                        LimitRow(limit: MobileUsageLimit(label: "Budget", left: left, resetsAt: nil), now: now)
                            .padding(.bottom, MousseTokens.space3)
                    }
                    if newest.usage.limits.isEmpty && newest.usage.budgetLeft == nil {
                        Text(stateWords(newest.usage.state)).font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
                            .padding(.bottom, MousseTokens.space2)
                    }
                }
                ForEach(Array(provider.readings.enumerated()), id: \.offset) { index, reading in
                    ReadingLine(reading: reading, now: now, several: several, other: index > 0)
                }
            }
            .padding(MousseTokens.space4)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

private struct LimitRow: View {
    let limit: MobileUsageLimit
    let now: Int64

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 0) {
                Text(limit.label).font(MousseType.callout).foregroundStyle(MousseColor.text)
                Spacer(minLength: MousseTokens.space2)
                Text("\(Int(limit.left.rounded()))% left").font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
                if let resets = limit.resetsAt {
                    Text(" · resets \(untilWords(resets, now: now))").font(MousseType.footnote).foregroundStyle(MousseColor.textMuted)
                }
            }
            .lineLimit(1)
            ShareMeter(left: limit.left)
        }
        .accessibilityElement(children: .combine)
    }
}

/// A quiet line per computer: where the reading came from and when; another computer's own numbers when they differ.
private struct ReadingLine: View {
    let reading: MobileUsageReading
    let now: Int64
    let several: Bool
    let other: Bool

    var body: some View {
        var words: [String] = []
        if several { words.append(reading.computerName) }
        words.append("via \(reading.bot)")
        if let at = reading.usage.readAt { words.append("read \(agoWords(at, now: now))") }
        if let accounts = reading.usage.accounts, accounts.count == 2, accounts[1] > 1 {
            words.append("\(accounts[0]) of \(accounts[1]) sign-ins")
        }
        if other, let tightest = reading.usage.limits.min(by: { $0.left < $1.left }) {
            words.append("\(tightest.label) \(Int(tightest.left.rounded()))% left")
        }
        return HStack(spacing: 6) {
            IconView(icon: MousseIcons.computer, size: 13, color: MousseColor.textMuted)
            Text(words.joined(separator: " · ")).font(MousseType.caption).foregroundStyle(MousseColor.textMuted).lineLimit(1)
        }
        .padding(.top, 2)
        .accessibilityElement(children: .combine)
    }
}

private func shareInk(_ left: Double) -> Color {
    left <= 10 ? MousseColor.danger : left <= 25 ? MousseColor.warning : MousseColor.textSecondary
}

private func stateWords(_ state: String) -> String {
    switch state {
    case "reading": return "Reading…"
    case "no_info": return "This provider reports no limits."
    case "read_failed": return "Couldn’t read it last time."
    default: return "Nothing to show."
    }
}
