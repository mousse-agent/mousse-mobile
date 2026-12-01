import SwiftUI

/// Debug-only demo mode: the real views on fixture data. Launch arguments (read through UserDefaults):
/// -demo 1 -route home/bots -theme dark [-font 1.6] [-world empty]. Routes: docs/agent-ui-loop.md.
struct DemoRoot: View {
    let world: DemoWorld
    let route: [String]
    let theme: String?
    let font: Double?
    /// "os" keeps the phone's own recognizer, to try it; else a fake hears a sentence.
    var dictation: String? = nil

    static func launched() -> DemoRoot? {
        let settings = UserDefaults.standard
        guard settings.string(forKey: "demo") != nil,
              let world = DemoWorld(empty: settings.string(forKey: "world") == "empty") else { return nil }
        return DemoRoot(
            world: world,
            route: (settings.string(forKey: "route") ?? "").split(separator: "/").map(String.init),
            theme: settings.string(forKey: "theme"),
            font: settings.string(forKey: "font").flatMap(Double.init),
            dictation: settings.string(forKey: "dictation"))
    }

    var body: some View {
        ZStack {
            MousseColor.canvas.ignoresSafeArea()
            screen
        }
        .tint(MousseColor.accentText)
        .environment(\.coreObjects, world.core)
        .environment(\.dictationSource, dictation == "os" ? { OsDictationSource() } : { DemoDictationSource() })
        .preferredColorScheme(theme == "dark" ? .dark : theme == "light" ? .light : nil)
        .dynamicTypeSize((font ?? 1) >= 1.5 ? .accessibility2 : (font ?? 1) > 1.1 ? .xxLarge : .large)
    }

    @ViewBuilder private var screen: some View {
        if route.first == "components" {
            ComponentGallery(section: route.count > 1 ? route[1] : nil)
        } else if route.first == "icons" {
            IconCatalogue(part: route.count > 1 ? route[1] : nil)
        } else if route.first == "pairing" {
            let step = route.count > 1 ? DemoPairing.step(route[1]) : nil
            NavigationView {
                PairingView(engine: DemoPairing(first: step ?? .connecting),
                            invitationURL: step == nil ? nil : URL(string: "mousse://pair#demo"))
            }
            .navigationViewStyle(.stack)
        } else if route.count > 3, route[1] == "bot" {
            // studio/bot/b-plusie/<section> opens the bot's panel there; …/mini shows the browser's small window;
            // …/actions/<state> opens the chat with a message action under way. The chat is the root here: pushed over
            // the home, the panel would be a second push at launch, which the navigation view undoes.
            let computer = route[0]
            NavigationView {
                BotsView(sessions: world.sessions, computer: computer,
                         computerName: world.computers.first { $0.identity == computer }?.name ?? "",
                         bot: world.botView(computer, bot: route[2]).bots.first)
                    .environment(\.botPanelStart, route[3] == "actions" ? nil : route[3])
                    .environment(\.messageActionsStart, actions)
            }
            .navigationViewStyle(.stack)
        } else {
            AppRoot(sessions: world.sessions, pairing: DemoPairing(first: .connecting), start: start)
                .environment(\.messageActionsStart, actions)
        }
    }

    /// `<computer>/thread/<id>/actions/<state>` and `<computer>/bot/<id>/actions/<state>`: the message action a chat opens
    /// with on its newest messages (select, select2, reply, quote, text, speak).
    private var actions: String? {
        route.count > 4 && route[3] == "actions" ? route[4] : nil
    }

    /// Where the home opens for the route.
    private var start: HomeStart {
        let first = route.first ?? "home"
        let second = route.count > 1 ? route[1] : nil
        switch first {
        case "home":
            switch second {
            case "bots": return HomeStart(tab: HomeTabKey.bots)
            case "usage": return HomeStart(tab: HomeTabKey.usage)
            case "archived": return HomeStart(stack: [.archived])
            case "select": return HomeStart(selecting: 2)
            case "filter": return HomeStart(filter: route.count > 2 ? route[2] : HomeFilter.all)
            case "project": return HomeStart(filter: "p:" + route.dropFirst(2).joined(separator: "/"))
            default: return HomeStart()
            }
        case "new":
            return HomeStart(newThread: true, newProject: second)
        case "settings", "computers":
            return HomeStart(stack: [.settings] + (second.map { [.computer($0)] } ?? []))
        default:
            let id = route.count > 2 ? route[2] : ""
            switch second {
            case "thread": return HomeStart(stack: [.thread(computer: first, id: id, title: world.threadTitle(id))])
            case "bot": return HomeStart(tab: HomeTabKey.bots, stack: [.bot(computer: first, id: id, name: world.botName(first, id: id))])
            default: return HomeStart()
            }
        }
    }
}
