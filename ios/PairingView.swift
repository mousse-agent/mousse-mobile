import SwiftUI

struct PairingView: View {
    let engine: MobilePairing
    let invitationURL: URL?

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
            VStack(alignment: .leading, spacing: 16) {
                Text("Use another computer")
                    .font(MousseType.largeTitle)
                    .foregroundStyle(MousseColor.text)
                    .accessibilityAddTraits(.isHeader)

                if let step {
                    progress(step)
                } else if pending {
                    if !discoveryDenied {
                        Working(text: "Connecting…")
                    }
                    if let continueWithoutDiscovery, discoveryDenied {
                        Button("Continue", action: continueWithoutDiscovery)
                            .buttonStyle(MousseButtonStyle(kind: .primary, full: true))
                    }
                    Button("Cancel", action: reset).buttonStyle(MousseButtonStyle(kind: .quiet, full: true))
                } else {
                    entryForm
                }
                if let message { Text(message).font(MousseType.callout).foregroundStyle(MousseColor.danger) }
                if discoveryDenied {
                    Text("Allow Local Network access to find Mousse on the same Wi-Fi.")
                        .font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
                    Button("Open Settings") {
                        if let settings = URL(string: UIApplication.openSettingsURLString) {
                            UIApplication.shared.open(settings)
                        }
                    }
                    .buttonStyle(MousseButtonStyle(full: true))
                }
                Text("engine protocol \(engineProtocol())")
                    .font(MousseType.caption.monospacedDigit())
                    .foregroundStyle(MousseColor.textMuted)
                    .accessibilityIdentifier("engine-protocol")
            }
            .frame(maxWidth: 440, alignment: .leading)
            .padding(.horizontal, 24).padding(.bottom, 24)
            .frame(maxWidth: .infinity)
        }
        .background(MousseColor.canvas.ignoresSafeArea())
        .fullScreenCover(isPresented: $scanner) {
            ScannerScreen {
                scanner = false
            } found: { value in
                scanner = false
                startInvitation(value, arrival: .inAppScan)
            } unavailable: {
                scanner = false
                message = "Couldn’t open the camera. Check camera access in Settings."
            }
        }
        .task(id: invitationURL) {
            guard let url = invitationURL, attempt == nil, !pending else { return }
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
            VStack(alignment: .leading, spacing: 12) {
                IconTile(icon: MousseIcons.scan, size: 44)
                Text("On the other computer, choose Let a device in.")
                    .font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .mousseCard(padding: 20)
            Button {
                message = nil
                scanner = true
            } label: {
                HStack(spacing: 8) {
                    IconView(icon: MousseIcons.scan, size: 18, color: MousseColor.accentText)
                    Text("Scan QR code")
                }
            }
            .buttonStyle(MousseButtonStyle(kind: .primary, full: true))
            HStack(spacing: 8) {
                Button { changeEntry(.link) } label: {
                    HStack(spacing: 8) { IconView(icon: MousseIcons.link, size: 18, color: MousseColor.text); Text("Paste link") }
                }
                .buttonStyle(MousseButtonStyle(full: true))
                Button { changeEntry(.ip) } label: {
                    HStack(spacing: 8) { IconView(icon: MousseIcons.computer, size: 18, color: MousseColor.text); Text("Pair with IP") }
                }
                .buttonStyle(MousseButtonStyle(full: true))
            }
        case .link:
            MousseField(label: "Paste the link") {
                TextField("", text: $link, prompt: Text("mousse://pair…").foregroundColor(MousseColor.placeholder))
                    .accessibilityIdentifier("invitation-link")
                    .textContentType(.URL)
                    .keyboardType(.URL)
                    .textInputAutocapitalization(.never)
                    .disableAutocorrection(true)
            }
            Button("Continue") { startInvitation(link, arrival: .linkOrPaste) }
                .buttonStyle(MousseButtonStyle(kind: .primary, full: true))
                .disabled(link.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            Button("Back", action: reset).buttonStyle(MousseButtonStyle(kind: .quiet, full: true))
        case .ip:
            MousseField(label: "Address") {
                TextField("", text: $address, prompt: Text("192.168.1.20:47100").foregroundColor(MousseColor.placeholder))
                    .accessibilityIdentifier("pairing-address")
                    .textInputAutocapitalization(.never)
                    .disableAutocorrection(true)
            }
            MousseField(label: "Code") {
                SecureField("", text: $code, prompt: Text("XXXX-XXXX-XXXX").foregroundColor(MousseColor.placeholder))
                    .accessibilityIdentifier("pairing-code")
                    .textInputAutocapitalization(.characters)
                    .disableAutocorrection(true)
                    .font(MousseType.code)
            }
            if !engine.directAvailable() {
                Text("Update networking to pair with an IP address.")
                    .font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
            }
            Button("Connect", action: startDirect)
                .buttonStyle(MousseButtonStyle(kind: .primary, full: true))
                .disabled(!engine.directAvailable() || address.isEmpty || code.isEmpty)
            Button("Back", action: reset).buttonStyle(MousseButtonStyle(kind: .quiet, full: true))
        }
    }

    @ViewBuilder private func progress(_ step: PairingStep) -> some View {
        let location = entry == .ip ? address : "the other computer"
        switch step {
        case .connecting:
            Working(text: "Connecting to \(location)…")
            cancelButton
        case .checkingCode:
            Working(text: "Checking the code…")
            cancelButton
        case let .needsCode(attemptsLeft, retry):
            Text("Type the code shown on the other computer.").font(MousseType.body).foregroundStyle(MousseColor.text)
            if retry {
                Text("That code didn’t work. If you typed it exactly, the link may have been swapped. Get a new one another way.")
                    .font(MousseType.callout).foregroundStyle(MousseColor.danger)
                Text(tries(attemptsLeft)).font(MousseType.footnote).foregroundStyle(MousseColor.textSecondary)
            }
            CodeBoxes(code: $code)
            Button("Confirm", action: submitCode)
                .buttonStyle(MousseButtonStyle(kind: .primary, full: true))
                .disabled(code.utf8.count != 6 || !code.utf8.allSatisfy { (48...57).contains($0) })
            cancelButton
        case let .waitingForAllow(shortId):
            VStack(alignment: .leading, spacing: 12) {
                HStack(spacing: 12) {
                    Spinner(size: 18, color: MousseColor.accent)
                    Text("Waiting for Allow on \(location)").font(MousseType.bodyStrong).foregroundStyle(MousseColor.text)
                }
                Text("This device: \(shortId)").font(MousseType.code).foregroundStyle(MousseColor.textSecondary)
                    .padding(.horizontal, 12).padding(.vertical, 8)
                    .background(MousseColor.sunken, in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .mousseCard(padding: 20)
            cancelButton
        case .reconnecting:
            Working(text: "Reconnecting to \(location)…")
            cancelButton
        case .cancelling:
            Working(text: "Cancelling…")
        case let .paired(_, name, sessionError):
            VStack(alignment: .leading, spacing: 12) {
                IconTile(icon: MousseIcons.check, color: MousseColor.success, size: 44)
                Text("Paired with \(name)").font(MousseType.headline).foregroundStyle(MousseColor.text)
                if let sessionError { Text(errorText(sessionError)).font(MousseType.callout).foregroundStyle(MousseColor.textSecondary) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .mousseCard(padding: 20)
            Button("Done", action: reset).buttonStyle(MousseButtonStyle(kind: .primary, full: true))
        case let .failed(error, attemptsLeft):
            VStack(alignment: .leading, spacing: 12) {
                IconTile(icon: MousseIcons.alert, color: MousseColor.danger, size: 44)
                Text(errorText(error, attemptsLeft: attemptsLeft)).font(MousseType.bodyStrong).foregroundStyle(MousseColor.text)
                if hasTailnetRoute && (error == .NoRoute || error == .Unreachable) {
                    Text("If you’re using Tailscale, turn it on on this phone and try again.")
                        .font(MousseType.callout).foregroundStyle(MousseColor.textSecondary)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .mousseCard(padding: 20)
            if hasDiscoveryRoute && (error == .NoRoute || error == .Unreachable) {
                Button("Scan QR code") {
                    reset()
                    scanner = true
                }
                .buttonStyle(MousseButtonStyle(kind: .primary, full: true))
                Button("Paste link") { changeEntry(.link) }.buttonStyle(MousseButtonStyle(full: true))
            }
            Button("Back") { changeEntry(entry) }.buttonStyle(MousseButtonStyle(kind: .quiet, full: true))
        case .cancelled:
            Text("Cancelled.").font(MousseType.body).foregroundStyle(MousseColor.textSecondary)
            Button("Back") { changeEntry(entry) }.buttonStyle(MousseButtonStyle(kind: .quiet, full: true))
        }
    }

    private var cancelButton: some View {
        Button("Cancel") { attempt?.cancel() }.buttonStyle(MousseButtonStyle(kind: .quiet, full: true))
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
                        if details.hasAlternativeRoute {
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

private struct Working: View {
    let text: String
    var body: some View {
        HStack(spacing: 12) {
            Spinner(size: 18, color: MousseColor.accent)
            Text(text).font(MousseType.body).foregroundStyle(MousseColor.text)
        }
        .padding(.vertical, 8)
        .accessibilityElement(children: .combine)
    }
}

/// Six digit boxes over one hidden field, so paste and one-time-code autofill still work.
private struct CodeBoxes: View {
    @Binding var code: String
    @FocusState private var focused: Bool

    var body: some View {
        ZStack {
            SecureField("Code", text: Binding(get: { code }, set: { code = String($0.filter(\.isNumber).prefix(6)) }))
                .accessibilityIdentifier("pairing-code")
                .keyboardType(.numberPad)
                .textContentType(.oneTimeCode)
                .focused($focused)
                .opacity(0.02)
            HStack(spacing: 8) {
                ForEach(0..<6, id: \.self) { index in
                    let chars = Array(code)
                    let active = focused && index == chars.count
                    Text(index < chars.count ? String(chars[index]) : "")
                        .font(MousseType.title)
                        .foregroundStyle(MousseColor.text)
                        .frame(maxWidth: .infinity, minHeight: 56)
                        .background(MousseColor.raised, in: RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous))
                        .overlay(RoundedRectangle(cornerRadius: MousseTokens.radiusControl, style: .continuous)
                            .stroke(active ? MousseColor.accent : MousseColor.lineStrong, lineWidth: active ? 1.5 : 1))
                }
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
        .contentShape(Rectangle())
        .onTapGesture { focused = true }
        .onAppear { focused = true }
    }
}

/// The in-app QR scanner: the camera behind a lit square frame, with the desktop wording under it.
private struct ScannerScreen: View {
    let close: () -> Void
    let found: (String) -> Void
    let unavailable: () -> Void

    var body: some View {
        ZStack(alignment: .top) {
            Color.black.ignoresSafeArea()
            PairingScanner(onScan: found, onUnavailable: unavailable).ignoresSafeArea()
            GeometryReader { proxy in
                let side = min(proxy.size.width, proxy.size.height) * 0.68
                let frame = CGRect(x: (proxy.size.width - side) / 2, y: (proxy.size.height - side) / 2.4, width: side, height: side)
                ZStack {
                    Path { path in
                        path.addRect(CGRect(origin: .zero, size: proxy.size))
                        path.addRoundedRect(in: frame, cornerSize: CGSize(width: 28, height: 28), style: .continuous)
                    }
                    .fill(Color.black.opacity(0.55), style: FillStyle(eoFill: true))
                    ScanCorners(frame: frame).stroke(Color(red: 0.757, green: 0.651, blue: 0.859), style: StrokeStyle(lineWidth: 4, lineCap: .round))
                }
            }
            .ignoresSafeArea()
            .allowsHitTesting(false)
            HStack {
                IconButton(icon: MousseIcons.close, label: "Close", color: .white, action: close)
                Spacer()
            }
            .padding(.horizontal, 4)
            VStack {
                Spacer()
                Text("Scan the QR code shown on the other computer.")
                    .font(MousseType.callout).foregroundStyle(.white).multilineTextAlignment(.center)
                    .padding(.horizontal, 32).padding(.bottom, 40)
            }
        }
    }
}

private struct ScanCorners: Shape {
    let frame: CGRect
    func path(in rect: CGRect) -> Path {
        let arm = frame.width * 0.16, r: CGFloat = 28
        var path = Path()
        let (l, t, rr, b) = (frame.minX, frame.minY, frame.maxX, frame.maxY)
        path.move(to: CGPoint(x: l, y: t + arm)); path.addLine(to: CGPoint(x: l, y: t + r))
        path.addQuadCurve(to: CGPoint(x: l + r, y: t), control: CGPoint(x: l, y: t)); path.addLine(to: CGPoint(x: l + arm, y: t))
        path.move(to: CGPoint(x: rr - arm, y: t)); path.addLine(to: CGPoint(x: rr - r, y: t))
        path.addQuadCurve(to: CGPoint(x: rr, y: t + r), control: CGPoint(x: rr, y: t)); path.addLine(to: CGPoint(x: rr, y: t + arm))
        path.move(to: CGPoint(x: rr, y: b - arm)); path.addLine(to: CGPoint(x: rr, y: b - r))
        path.addQuadCurve(to: CGPoint(x: rr - r, y: b), control: CGPoint(x: rr, y: b)); path.addLine(to: CGPoint(x: rr - arm, y: b))
        path.move(to: CGPoint(x: l + arm, y: b)); path.addLine(to: CGPoint(x: l + r, y: b))
        path.addQuadCurve(to: CGPoint(x: l, y: b - r), control: CGPoint(x: l, y: b)); path.addLine(to: CGPoint(x: l, y: b - arm))
        return path
    }
}
