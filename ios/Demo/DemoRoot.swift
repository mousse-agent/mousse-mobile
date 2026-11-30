import SwiftUI

/// Debug-only demo mode: the real views on fixture data. Launch arguments (read through UserDefaults):
/// -demo 1 -route studio/bot/b-plusie -theme dark [-font 1.6] [-world empty]. Routes: docs/agent-ui-loop.md.
struct DemoRoot: View {
    let world: DemoWorld
    let route: [String]
    let theme: String?
    let font: Double?

    static func launched() -> DemoRoot? {
        let settings = UserDefaults.standard
        guard settings.string(forKey: "demo") != nil,
              let world = DemoWorld(empty: settings.string(forKey: "world") == "empty") else { return nil }
        return DemoRoot(
            world: world,
            route: (settings.string(forKey: "route") ?? "").split(separator: "/").map(String.init),
            theme: settings.string(forKey: "theme"),
            font: settings.string(forKey: "font").flatMap(Double.init))
    }

    var body: some View {
        ZStack {
            MousseColor.canvas.ignoresSafeArea()
            screen
        }
        .tint(MousseColor.accentText)
        .environment(\.coreObjects, world.core)
        .preferredColorScheme(theme == "dark" ? .dark : theme == "light" ? .light : nil)
        .dynamicTypeSize((font ?? 1) >= 1.5 ? .accessibility2 : (font ?? 1) > 1.1 ? .xxLarge : .large)
    }

    @ViewBuilder private var screen: some View {
        let first = route.first ?? "computers"
        let id = route.count > 2 ? route[2] : nil
        if first == "components" {
            ComponentGallery(section: route.count > 1 ? route[1] : nil)
        } else if first == "computers" {
            ComputerListsView(sessions: world.sessions, pairing: DemoPairing(first: .connecting))
        } else if first == "pairing" {
            let step = route.count > 1 ? DemoPairing.step(route[1]) : nil
            NavigationView {
                PairingView(engine: DemoPairing(first: step ?? .connecting),
                            invitationURL: step == nil ? nil : URL(string: "mousse://pair#demo"))
            }
            .navigationViewStyle(.stack)
        } else if let computer = world.computers.first(where: { $0.identity == first }) {
            NavigationView {
                switch route.count > 1 ? route[1] : "" {
                case "thread":
                    ThreadView(sessions: world.sessions, computer: computer.identity,
                               computerName: computer.name, thread: world.threadRow(id ?? ""))
                case "bots":
                    BotsView(sessions: world.sessions, computer: computer.identity)
                case "bot":
                    // studio/bot/b-plusie/<section> opens the bot's panel there; …/mini shows the browser's small window.
                    BotsView(sessions: world.sessions, computer: computer.identity,
                             bot: world.botView(computer.identity, bot: id).bots.first)
                        .environment(\.botPanelStart, route.count > 3 ? route[3] : nil)
                case "new":
                    ComputerThreadsView(sessions: world.sessions, computer: computer)
                        .sheet(isPresented: .constant(true)) {
                            NewThreadSheet(start: world.core.threadStart(world.sessions, computer: computer.identity),
                                           computerName: computer.name) { _ in }
                        }
                default:
                    ComputerThreadsView(sessions: world.sessions, computer: computer)
                }
            }
            .navigationViewStyle(.stack)
        } else {
            Text("Unknown demo route: \(route.joined(separator: "/"))")
        }
    }
}
