import SwiftUI

/// Debug-only: the whole icon catalogue on demo route `icons` (docs/agent-ui-loop.md): every line icon and provider
/// mark with its name, in the theme the route asks for, and how desktop's provider ids map onto the marks.
/// `icons/marks` and `icons/lines` show one half each, so each fits a screenshot or two.
struct IconCatalogue: View {
    let part: String?

    private static let sizes = [MousseMarks.claude, MousseMarks.openai, MousseMarks.google, MousseMarks.copilot,
                                MousseMarks.antigravity, MousseMarks.meta]
    private static let ids = ["claude:work", "codex", "pi:openrouter", "acp:gemini", "acp:my-agent", "pi:local-ollama"]

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                HomeTitleBar(title: "Icons") { EmptyView() }
                if part != "lines" {
                    label("Provider marks · \(MousseMarks.all.count) + generic", icon: MousseIcons.provider)
                    cells(MousseMarks.all + [MousseIcons.provider], size: 28)
                    label("Marks at 14, 16 and 20")
                    sizesRow
                    label("Provider ids")
                    VStack(alignment: .leading, spacing: 6) {
                        ForEach(Self.ids, id: \.self) { id in
                            HStack(spacing: 8) {
                                IconView(icon: providerIcon(id), size: 18, color: MousseColor.text)
                                Text("\(id) → \(MousseIconKeys.providerKey(id))").font(MousseType.footnote)
                                    .foregroundStyle(MousseColor.textSecondary)
                            }
                        }
                    }
                    .padding(.horizontal, MousseTokens.space4)
                }
                if part == nil || part == "lines" {
                    label("Line icons · \(MousseIcons.all.count)")
                    cells(MousseIcons.all, size: 24)
                }
            }
            .padding(.bottom, MousseTokens.space6)
        }
        .background(MousseColor.canvas.ignoresSafeArea())
    }

    private func label(_ text: String, icon: MousseIcon? = nil) -> some View {
        SectionLabel(text: text, icon: icon)
            .padding(.leading, MousseTokens.space4).padding(.top, MousseTokens.space4).padding(.bottom, 6)
    }

    private var sizesRow: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 64), spacing: 14, alignment: .leading)], alignment: .leading, spacing: 8) {
            ForEach(Self.sizes, id: \.name) { icon in
                HStack(alignment: .bottom, spacing: 4) {
                    ForEach([14, 16, 20], id: \.self) { size in IconView(icon: icon, size: CGFloat(size), color: MousseColor.text) }
                }
            }
        }
        .padding(.horizontal, MousseTokens.space4)
    }

    private func cells(_ icons: [MousseIcon], size: CGFloat) -> some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 68), spacing: 4)], spacing: 4) {
            ForEach(icons, id: \.name) { icon in
                VStack(spacing: 2) {
                    IconView(icon: icon, size: size, color: MousseColor.text)
                        .frame(width: 40, height: 40)
                        .background(MousseColor.raised, in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
                    Text(icon.name).font(MousseType.caption).foregroundStyle(MousseColor.textMuted).lineLimit(1)
                        .minimumScaleFactor(0.8)
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(icon.name)
            }
        }
        .padding(.horizontal, MousseTokens.space3)
    }
}
