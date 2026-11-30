import SwiftUI

struct PairingView: View {
    let engine: MobilePairing

    private enum Entry { case choices, link, ip }
    @State private var entry = Entry.choices
    @State private var scanner = false
    @State private var link = ""
    @State private var address = ""
    @State private var code = ""
    @State private var message: String?
    @State private var discoveryDenied = false
    @State private var hasDiscoveryRoute = false
    @State private var hasTailnetRoute = false
    @State private var continueWithoutDiscovery: (() -> Void)?
    @State private var discovery: PairingDiscovery?
    @State private var pending = false
    @State private var attempt: PairingAttempt?
    @State private var step: PairingStep?
    @State private var observer: Task<Void, Never>?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                Text("Use another computer")
                    .font(.largeTitle.weight(.semibold))
                    .accessibilityAddTraits(.isHeader)

                if let step {
                    progress(step)
                } else if pending {
                    if !discoveryDenied {
                        ProgressView("Connecting…")
                    }
                    if let continueWithoutDiscovery, discoveryDenied {
                        Button("Continue", action: continueWithoutDiscovery)
                            .buttonStyle(.borderedProminent)
                    }
                    Button("Cancel", action: reset)
                } else {
                    entryForm
                }
                if let message { Text(message).foregroundStyle(.secondary) }
                if discoveryDenied {
                    Text("Allow Local Network access to find Mousse on the same Wi-Fi.")
                        .foregroundStyle(.secondary)
                    Button("Open Settings") {
                        if let settings = URL(string: UIApplication.openSettingsURLString) {
                            UIApplication.shared.open(settings)
                        }
                    }
                }
                Text("engine protocol \(engineProtocol())")
                    .font(.footnote.monospacedDigit())
                    .foregroundStyle(.secondary)
                    .accessibilityIdentifier("engine-protocol")
            }
            .frame(maxWidth: 440, alignment: .leading)
            .padding(24)
            .frame(maxWidth: .infinity)
        }
        .sheet(isPresented: $scanner) {
            VStack(alignment: .leading, spacing: 16) {
                HStack {
                    Text("Scan QR code").font(.headline)
                    Spacer()
                    Button("Cancel") { scanner = false }
                }
                PairingScanner { value in
                    scanner = false
                    startInvitation(value, arrival: .inAppScan)
                } onUnavailable: {
                    scanner = false
                    message = "Couldn’t open the camera. Check camera access in Settings."
                }
            }
            .padding()
        }
        .onOpenURL { url in
            guard url.scheme?.lowercased() == "mousse", url.host?.lowercased() == "pair",
                  attempt == nil, !pending else { return }
            reset()
            scanner = false
            entry = .link
            startInvitation(url.absoluteString, arrival: .linkOrPaste)
        }
        .onDisappear(perform: reset)
    }

    @ViewBuilder private var entryForm: some View {
        switch entry {
        case .choices:
            Text("On the other computer, choose Let a device in.")
                .foregroundStyle(.secondary)
            Button("Scan QR code") {
                message = nil
                scanner = true
            }
            .buttonStyle(.borderedProminent)
            Button("Paste link") { changeEntry(.link) }
            Button("Pair with IP") { changeEntry(.ip) }
        case .link:
            TextField("Paste the link", text: $link)
                .accessibilityIdentifier("invitation-link")
                .textContentType(.URL)
                .keyboardType(.URL)
                .textInputAutocapitalization(.never)
                .disableAutocorrection(true)
                .textFieldStyle(.roundedBorder)
            Button("Continue") { startInvitation(link, arrival: .linkOrPaste) }
                .buttonStyle(.borderedProminent)
                .disabled(link.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            Button("Back", action: reset)
        case .ip:
            TextField("Address", text: $address, prompt: Text("192.168.1.20:47100"))
                .accessibilityIdentifier("pairing-address")
                .textInputAutocapitalization(.never)
                .disableAutocorrection(true)
                .textFieldStyle(.roundedBorder)
            SecureField("Code", text: $code, prompt: Text("XXXX-XXXX-XXXX"))
                .accessibilityIdentifier("pairing-code")
                .textInputAutocapitalization(.characters)
                .disableAutocorrection(true)
                .textFieldStyle(.roundedBorder)
            if !engine.directAvailable() {
                Text("Update networking to pair with an IP address.")
                    .foregroundStyle(.secondary)
            }
            Button("Connect", action: startDirect)
                .buttonStyle(.borderedProminent)
                .disabled(!engine.directAvailable() || address.isEmpty || code.isEmpty)
            Button("Back", action: reset)
        }
    }

    @ViewBuilder private func progress(_ step: PairingStep) -> some View {
        let location = entry == .ip ? address : "the other computer"
        switch step {
        case .connecting:
            ProgressView("Connecting to \(location)…")
            cancelButton
        case .checkingCode:
            ProgressView("Checking the code…")
            cancelButton
        case let .needsCode(attemptsLeft, retry):
            Text("Type the code shown on the other computer.")
            if retry {
                Text("That code didn’t work. If you typed it exactly, the link may have been swapped. Get a new one another way.")
                    .foregroundStyle(.secondary)
                Text(tries(attemptsLeft)).foregroundStyle(.secondary)
            }
            SecureField("Code", text: $code)
                .accessibilityIdentifier("pairing-code")
                .keyboardType(.numberPad)
                .textFieldStyle(.roundedBorder)
            Button("Confirm", action: submitCode)
                .buttonStyle(.borderedProminent)
                .disabled(code.utf8.count != 6 || !code.utf8.allSatisfy { (48...57).contains($0) })
            cancelButton
        case let .waitingForAllow(shortId):
            ProgressView("Waiting for Allow on \(location)")
            Text("This device: \(shortId)").font(.system(.body, design: .monospaced))
            cancelButton
        case .reconnecting:
            ProgressView("Reconnecting to \(location)…")
            cancelButton
        case .cancelling:
            ProgressView("Cancelling…")
        case let .paired(_, name, sessionError):
            Text("Paired with \(name)").font(.headline)
            if let sessionError { Text(errorText(sessionError)) }
            Button("Done", action: reset)
        case let .failed(error, attemptsLeft):
            Text(errorText(error, attemptsLeft: attemptsLeft))
            if hasTailnetRoute && (error == .NoRoute || error == .Unreachable) {
                Text("If you’re using Tailscale, turn it on on this phone and try again.")
                    .foregroundStyle(.secondary)
            }
            if hasDiscoveryRoute && (error == .NoRoute || error == .Unreachable) {
                Button("Scan QR code") {
                    reset()
                    scanner = true
                }
                Button("Paste link") { changeEntry(.link) }
            }
            Button("Back") { changeEntry(entry) }
        case .cancelled:
            Text("Cancelled.")
            Button("Back") { changeEntry(entry) }
        }
    }

    private var cancelButton: some View {
        Button("Cancel") { attempt?.cancel() }
    }

    private func startInvitation(_ input: String, arrival: InvitationArrival) {
        guard attempt == nil, !pending else { return }
        message = nil
        discoveryDenied = false
        link = ""
        do {
            let details = try engine.inspectInvitation(input: input, arrival: arrival)
            hasDiscoveryRoute = !details.discoveryInstances.isEmpty
            hasTailnetRoute = details.hasTailnetRoute
            let begin = {
                pending = false
                continueWithoutDiscovery = nil
                do {
                    let next = try engine.startInvitation(input: input, arrival: arrival, deviceName: deviceName)
                    discovery?.attach(next)
                    observe(next)
                } catch {
                    stopDiscovery()
                    message = errorText(error)
                }
            }
            if details.discoveryInstances.isEmpty {
                begin()
            } else {
                pending = true
                let browse = PairingDiscovery(details: details) { outcome in
                    guard pending else { return }
                    if outcome == .denied {
                        discoveryDenied = true
                        if !details.tcpCandidates.isEmpty {
                            continueWithoutDiscovery = {
                                stopDiscovery()
                                begin()
                            }
                        }
                    } else {
                        if outcome == .ready { discoveryDenied = false }
                        begin()
                    }
                }
                discovery = browse
                browse.start()
            }
        } catch {
            message = errorText(error)
        }
    }

    private func startDirect() {
        guard attempt == nil else { return }
        message = nil
        let submittedCode = code
        code = ""
        do {
            observe(try engine.startDirect(address: address, code: submittedCode, deviceName: deviceName))
        } catch {
            message = errorText(error)
        }
    }

    private var deviceName: String { UIDevice.current.model }

    private func submitCode() {
        guard let attempt else { return }
        message = nil
        let submittedCode = code
        code = ""
        do {
            try attempt.submitCode(code: submittedCode)
        } catch {
            message = errorText(error)
        }
    }

    private func observe(_ current: PairingAttempt) {
        attempt = current
        observer = Task { @MainActor in
            var status = current.status()
            while !Task.isCancelled {
                step = status.step
                switch status.step {
                case .paired, .failed, .cancelled:
                    attempt = nil
                    code = ""
                    stopDiscovery()
                    return
                default:
                    status = await current.nextStatus(afterRevision: status.revision)
                }
            }
        }
    }

    private func stopDiscovery() {
        discovery?.stop()
        discovery = nil
    }

    private func changeEntry(_ next: Entry) {
        reset()
        entry = next
    }

    private func reset() {
        pending = false
        continueWithoutDiscovery = nil
        stopDiscovery()
        attempt?.cancel()
        observer?.cancel()
        observer = nil
        attempt = nil
        step = nil
        entry = .choices
        link = ""
        address = ""
        code = ""
        message = nil
        discoveryDenied = false
        hasDiscoveryRoute = false
        hasTailnetRoute = false
    }

    private func tries(_ count: UInt8) -> String {
        "\(count) \(count == 1 ? "try" : "tries") left."
    }

    private func errorText(_ cause: Error, attemptsLeft: UInt8? = nil) -> String {
        switch cause as? PairingError {
        case .InvalidInvitation: return "This invitation no longer works. Ask for a new one."
        case .ScanInApp: return "Scan this QR code in Mousse."
        case .OwnDevice: return "That address is this device."
        case .InvalidAddress, .ForbiddenAddress: return "Mousse doesn’t connect to that address."
        case .InvalidCode: return entry == .ip ? "Type the 12-character code." : "Enter the 6-digit code."
        case .InvalidName: return "This device’s name can’t be sent."
        case .NoRoute, .Unreachable: return "Can’t reach that address."
        case .NotMousse: return "Can’t reach Mousse at that address."
        case .NeedsUpdate: return "That computer needs a Mousse update."
        case .AttemptsExhausted: return "No tries left. Ask for a new code."
        case .WrongCode: return "That code didn’t work." + (attemptsLeft.map { " " + tries($0) } ?? "")
        case .Declined: return "That computer didn’t allow it."
        case .NotAuthorized: return "That computer hasn’t allowed this device."
        case .Disconnected: return "Networking stopped before it finished. Connect again."
        case .Storage: return "Couldn’t save the pairing. Try again."
        case .Busy: return "That computer is busy. Try again."
        case .AppProtocol: return "Paired, but couldn’t open a session with that computer."
        case .CancelUnconfirmed: return "Check on the other computer whether pairing was cancelled."
        default: return "Couldn’t pair. Try again."
        }
    }
}
