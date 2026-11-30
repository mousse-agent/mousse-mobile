import SwiftTerm
import SwiftUI
import UIKit

struct WorkspaceTerminalsView: View {
    let workspace: MobileWorkspace
    @State private var rows: [TerminalRow]?
    @State private var error: String?
    @State private var creating = false
    @State private var opened: String?
    @State private var refresh = 0

    var body: some View {
        List {
            if let error {
                Text(error)
                Button("Try again") { refresh += 1 }
            } else if let rows {
                ForEach(rows, id: \.id) { row in
                    NavigationLink(row.label) {
                        RemoteTerminalScreen(workspace: workspace, id: row.id)
                    }
                }
                Button("New terminal") { create() }.disabled(creating)
                if creating { ProgressView("Opening terminal…") }
            } else {
                ProgressView("Loading terminals…")
            }
        }
        .background {
            NavigationLink(isActive: Binding(
                get: { opened != nil }, set: { if !$0 { opened = nil; refresh += 1 } }
            )) {
                if let opened { RemoteTerminalScreen(workspace: workspace, id: opened) }
            } label: { EmptyView() }
        }
        .navigationTitle("Terminals")
        .task(id: refresh) {
            error = nil
            do { rows = try await workspace.terminals() }
            catch let WorkspaceError.Call(_, message) { error = message }
            catch { if !Task.isCancelled { self.error = "Couldn’t list terminals." } }
        }
    }

    private func create() {
        creating = true
        Task {
            defer { creating = false }
            do { opened = try await workspace.createTerminal() }
            catch let WorkspaceError.Call(_, message) { error = message }
            catch { self.error = "Couldn’t open a terminal." }
        }
    }
}

private struct RemoteTerminalScreen: View {
    let workspace: MobileWorkspace
    let id: String
    @Environment(\.dismiss) private var dismiss
    @StateObject private var controller = RemoteTerminalController()
    @State private var stopping = false
    @State private var showStop = false

    var body: some View {
        VStack(spacing: 0) {
            if let message = controller.message {
                Text(message).font(.footnote).padding(8)
            }
            TerminalSurface(controller: controller)
        }
        .navigationTitle("Terminal")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            Button("End") { showStop = true }.disabled(!controller.ready || stopping)
        }
        .confirmationDialog("End this terminal?", isPresented: $showStop, titleVisibility: .visible) {
            Button("End terminal", role: .destructive) {
                stopping = true
                Task {
                    defer { stopping = false }
                    do {
                        try await workspace.killTerminal(terminal: id)
                        dismiss()
                    } catch let WorkspaceError.Call(_, message) { controller.message = message }
                    catch { controller.message = "Couldn’t end this terminal." }
                }
            }
        }
        .task(id: id) { await controller.connect(workspace: workspace, id: id) }
    }
}

private struct TerminalSurface: UIViewRepresentable {
    let controller: RemoteTerminalController
    func makeUIView(context: Context) -> TerminalView { controller.view }
    func updateUIView(_ view: TerminalView, context: Context) {}
}

private final class RemoteTerminalController: NSObject, ObservableObject, TerminalViewDelegate {
    @Published var message: String? = "Connecting…"
    @Published private(set) var ready = false
    lazy var view: TerminalView = {
        TerminalView.textInputDebugEnabled = false
        let view = TerminalView(frame: .zero, font: .monospacedSystemFont(ofSize: 13, weight: .regular),
                                options: TerminalOptions(scrollback: 2000))
        view.getTerminal().silentLog = true
        view.terminalDelegate = self
        return view
    }()
    private var terminal: MobileTerminal?
    private var generation: UInt64 = 0

    @MainActor
    func connect(workspace: MobileWorkspace, id: String) async {
        do {
            let terminal = try workspace.attach(terminal: id)
            self.terminal = terminal
            defer {
                terminal.stop()
                self.terminal = nil
                generation = 0
                ready = false
            }
            await withTaskCancellationHandler {
                while !Task.isCancelled, let event = await terminal.next() {
                    switch event {
                    case let .output(bytes, reset):
                        if reset {
                            generation = 0
                            ready = false
                            view.feed(byteArray: [27, 99][...])
                        } else {
                            view.feed(byteArray: Array(bytes)[...])
                        }
                    case let .ready(token):
                        generation = token
                        ready = true
                        message = nil
                        let size = view.getTerminal().getDims()
                        sizeChanged(source: view, newCols: size.cols, newRows: size.rows)
                    case let .paused(_, reason):
                        generation = 0
                        ready = false
                        message = reason
                    case .exited:
                        message = "Terminal ended."
                        return
                    }
                }
            } onCancel: { terminal.stop() }
        } catch {
            message = "Couldn’t attach to this terminal."
        }
    }

    func send(source: TerminalView, data: ArraySlice<UInt8>) {
        guard generation != 0 else { return }
        if terminal?.write(generation: generation, data: Data(data)) != true {
            message = "This input couldn’t be sent."
        }
    }

    func sizeChanged(source: TerminalView, newCols: Int, newRows: Int) {
        guard newCols > 0, newRows > 0 else { return }
        _ = terminal?.resize(generation: generation, cols: UInt32(newCols), rows: UInt32(newRows))
    }

    func setTerminalTitle(source: TerminalView, title: String) {}
    func hostCurrentDirectoryUpdate(source: TerminalView, directory: String?) {}
    func rangeChanged(source: TerminalView, startY: Int, endY: Int) {}
    func scrolled(source: TerminalView, position: Double) {}
    func requestOpenLink(source: TerminalView, link: String, params: [String: String]) {}
}
