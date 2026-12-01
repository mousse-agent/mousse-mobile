import Foundation
import Network

/// Browse for ticket instance names and resolve them without opening a connection.
final class PairingDiscovery: NSObject, NetServiceDelegate {
    enum Outcome { case ready, denied, unavailable }

    private let browser: NWBrowser
    private let instances: Set<String>
    private var onStatus: ((Outcome) -> Void)?
    private var services: [String: NetService] = [:]
    private var results: [String: [String]] = [:]
    private var attempt: PairingAttempt?
    private var browseDeadline: DispatchWorkItem?

    init(details: InvitationDetails, onStatus: @escaping (Outcome) -> Void) {
        let parts = details.discoveryServiceType.split(separator: ".")
        let type = parts.prefix(2).joined(separator: ".")
        let domain = parts.dropFirst(2).joined(separator: ".") + "."
        browser = NWBrowser(for: .bonjour(type: type, domain: domain), using: .tcp)
        instances = Set(details.discoveryInstances)
        self.onStatus = onStatus
    }

    func start() {
        // This browse makes iOS ask for Local Network access; later browses for a direct path may run.
        LanBrowser.asked = true
        browser.stateUpdateHandler = { [weak self] state in
            switch state {
            case .ready:
                self?.waitForResolution()
            case .waiting(.dns(let error)) where error == kDNSServiceErr_PolicyDenied:
                // The same state can be reported while the permission prompt is open.
                // Keep the browser alive so Allow can still move it to .ready.
                self?.notify(.denied)
            case .waiting, .failed:
                self?.notify(.unavailable)
            default:
                break
            }
        }
        browser.browseResultsChangedHandler = { [weak self] results, _ in
            self?.update(Set(results.map(\.endpoint)))
        }
        browser.start(queue: .main)
    }

    private func waitForResolution() {
        guard onStatus != nil, browseDeadline == nil else { return }
        // Give native DNS-SD time to produce the first socket. Rust's own
        // route window starts only once there is work for it to do.
        let deadline = DispatchWorkItem { [weak self] in self?.notify(.ready) }
        browseDeadline = deadline
        DispatchQueue.main.asyncAfter(deadline: .now() + .seconds(3), execute: deadline)
    }

    private func notify(_ outcome: Outcome) {
        browseDeadline?.cancel()
        browseDeadline = nil
        let notify = onStatus
        if outcome != .denied { onStatus = nil }
        notify?(outcome)
    }

    func attach(_ attempt: PairingAttempt) {
        self.attempt = attempt
        for (name, addresses) in results {
            attempt.updateDiscovery(instance: name, addresses: addresses)
        }
    }

    func stop() {
        onStatus = nil
        browseDeadline?.cancel()
        browseDeadline = nil
        browser.stateUpdateHandler = nil
        browser.browseResultsChangedHandler = nil
        browser.cancel()
        for service in services.values { service.stop() }
        services.removeAll()
        results.removeAll()
        attempt = nil
    }

    private func update(_ endpoints: Set<NWEndpoint>) {
        var matches: [String: (type: String, domain: String)] = [:]
        for endpoint in endpoints {
            guard case let .service(name, type, domain, _) = endpoint,
                  instances.contains(name) else { continue }
            matches[name] = (type, domain)
        }
        for name in Set(services.keys).subtracting(matches.keys) {
            services.removeValue(forKey: name)?.stop()
            results.removeValue(forKey: name)
            attempt?.updateDiscovery(instance: name, addresses: [])
        }
        for (name, match) in matches where services[name] == nil {
            let type = match.type.hasSuffix(".") ? match.type : match.type + "."
            resolve(name: name, type: type, domain: match.domain)
        }
    }

    private func resolve(name: String, type: String, domain: String) {
        let service = NetService(domain: domain, type: type, name: name)
        services[name] = service
        service.delegate = self
        service.resolve(withTimeout: 2)
    }

    func netService(_ sender: NetService, didNotResolve errorDict: [String: NSNumber]) {
        guard services[sender.name] === sender else { return }
        services.removeValue(forKey: sender.name)
    }

    func netServiceDidResolveAddress(_ sender: NetService) {
        guard services[sender.name] === sender else { return }
        let sockets = (sender.addresses ?? []).compactMap(Self.socket)
        results[sender.name] = sockets
        attempt?.updateDiscovery(instance: sender.name, addresses: sockets)
        if !sockets.isEmpty { notify(.ready) }
    }

    private static func socket(_ data: Data) -> String? {
        guard data.count >= MemoryLayout<sockaddr>.size,
              data.count <= MemoryLayout<sockaddr_storage>.size else { return nil }
        return data.withUnsafeBytes { buffer -> String? in
            guard let baseAddress = buffer.baseAddress else { return nil }
            var storage = sockaddr_storage()
            withUnsafeMutableBytes(of: &storage) { destination in
                destination.baseAddress?.copyMemory(from: baseAddress, byteCount: data.count)
            }
            let family = Int32(storage.ss_family)
            guard family == AF_INET || family == AF_INET6 else { return nil }
            var host = [CChar](repeating: 0, count: Int(NI_MAXHOST))
            var port = [CChar](repeating: 0, count: Int(NI_MAXSERV))
            let result = withUnsafePointer(to: &storage) {
                $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                    getnameinfo($0, socklen_t(data.count), &host, socklen_t(host.count),
                                &port, socklen_t(port.count), NI_NUMERICHOST | NI_NUMERICSERV)
                }
            }
            guard result == 0 else { return nil }
            let ip = String(cString: host)
            let number = String(cString: port)
            return family == AF_INET6 ? "[\(ip)]:\(number)" : "\(ip):\(number)"
        }
    }
}
