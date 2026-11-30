import CryptoKit
import Foundation
#if !targetEnvironment(simulator)
import Security
#endif

final class AppleIdentitySigner: PlatformIdentitySigner {
    private static let lock = NSLock()
    #if targetEnvironment(simulator)
    private let key: P256.Signing.PrivateKey
    #else
    private let key: SecureEnclave.P256.Signing.PrivateKey
    #endif

    init(directory: URL) throws {
        Self.lock.lock()
        defer { Self.lock.unlock() }

        let file = directory.appendingPathComponent("identity-key-v1")
        let saved: Data?
        do {
            saved = try Data(contentsOf: file)
        } catch CocoaError.fileReadNoSuchFile {
            saved = nil
        }

        #if targetEnvironment(simulator)
        // The command-line simulator build has no Secure Enclave.
        if let saved = saved {
            key = try P256.Signing.PrivateKey(rawRepresentation: saved)
        } else {
            key = P256.Signing.PrivateKey()
            try key.rawRepresentation.write(to: file, options: [.atomic, .completeFileProtection])
        }
        #else
        if let saved = saved {
            key = try SecureEnclave.P256.Signing.PrivateKey(dataRepresentation: saved)
        } else {
            guard let access = SecAccessControlCreateWithFlags(
                nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly, .privateKeyUsage, nil
            ) else { throw IdentityError.PlatformKey }
            key = try SecureEnclave.P256.Signing.PrivateKey(accessControl: access)
            // This representation can only be reopened by the originating enclave.
            try key.dataRepresentation.write(to: file, options: [.atomic, .completeFileProtection])
        }
        #endif
    }

    func publicKeySec1() throws -> Data {
        key.publicKey.x963Representation
    }

    func signDer(record: Data) throws -> Data {
        do {
            return try key.signature(for: record).derRepresentation
        } catch {
            throw IdentityError.PlatformKey
        }
    }
}

func openMobileIdentity() throws -> MobileIdentity {
    let support = try FileManager.default.url(
        for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true
    )
    var directory = support.appendingPathComponent("Caller", isDirectory: true)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    var values = URLResourceValues()
    values.isExcludedFromBackup = true
    try directory.setResourceValues(values)
    let identity = try MobileIdentity(platform: AppleIdentitySigner(directory: directory), sandbox: directory.path)
    try identity.checkSession()
    #if targetEnvironment(simulator)
    if ProcessInfo.processInfo.arguments.contains("--check-identity") {
        let other = P256.Signing.PrivateKey().publicKey.x963Representation
        do {
            try identity.checkSessionPin(expectedSec1: other)
            throw IdentityError.InvalidCertificate
        } catch IdentityError.WrongIdentity {
            try identity.fingerprint().write(
                to: directory.appendingPathComponent("identity-check"),
                atomically: true, encoding: .utf8
            )
        }
    }
    #endif
    return identity
}
