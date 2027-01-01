import CryptoKit
import Foundation
import OperonRemoteKit
import Security

struct DeviceIdentity {
    let clientId: String
    let signingKey: P256.Signing.PrivateKey
    let publicKey65: Data
    let allowHash: String
}

struct PairedHostRecord: Codable, Equatable {
    var relayOrigin: String
    var channelId: String
    var hostPubB64: String
    var hostId: String?
    var hostName: String
    var deviceName: String
    /// The secret this phone shares with the Mac since pairing. Nil when it
    /// paired with an app or a Mac from before there was one.
    var resumeSecretB64: String?
}

struct OwnerSessionRecord: Codable, Equatable {
    let token: String
    let expiresAt: UInt64?
}

private struct StoredDeviceIdentity: Codable {
    let clientId: String
    let privateKeyRawB64: String
}

final class KeychainStore {
    static let shared = KeychainStore()

    private let service = "dev.operon.remote"
    private let identityAccount = "device_identity_v1"
    private let pairedHostAccount = "paired_host_v1"
    private let ownerSessionPrefix = "owner_session_v1:"
    private let biometricLockAccount = "biometric_lock_v1"
    private let legacyBiometricDefaultsKey = "operon.biometric_lock"

    private init() {}

    func loadOrCreateDeviceIdentity() throws -> DeviceIdentity {
        if let data = readData(account: identityAccount),
           let stored = try? JSONDecoder().decode(StoredDeviceIdentity.self, from: data),
           let keyRaw = try? Data(base64UrlEncoded: stored.privateKeyRawB64),
           let signingKey = try? P256.Signing.PrivateKey(rawRepresentation: keyRaw) {
            let pub65 = signingKey.publicKey.x963Representation
            return DeviceIdentity(
                clientId: stored.clientId.lowercased(),
                signingKey: signingKey,
                publicKey65: pub65,
                allowHash: RemoteCrypto.clientAllowHash(pub65)
            )
        }

        let clientId = UUID().uuidString.lowercased()
        let signingKey = P256.Signing.PrivateKey()
        let pub65 = signingKey.publicKey.x963Representation
        let stored = StoredDeviceIdentity(
            clientId: clientId,
            privateKeyRawB64: signingKey.rawRepresentation.base64UrlEncodedString()
        )
        try writeData(JSONEncoder().encode(stored), account: identityAccount)
        return DeviceIdentity(
            clientId: clientId,
            signingKey: signingKey,
            publicKey65: pub65,
            allowHash: RemoteCrypto.clientAllowHash(pub65)
        )
    }

    func loadPairedHost() -> PairedHostRecord? {
        guard let data = readData(account: pairedHostAccount) else {
            return nil
        }
        return try? JSONDecoder().decode(PairedHostRecord.self, from: data)
    }

    func savePairedHost(_ record: PairedHostRecord) throws {
        try writeData(JSONEncoder().encode(record), account: pairedHostAccount)
    }

    func clearPairedHost() {
        deleteItem(account: pairedHostAccount)
    }

    func loadOwnerSession(for relayOrigin: String) -> OwnerSessionRecord? {
        guard let data = readData(account: ownerSessionPrefix + relayOrigin) else {
            return nil
        }
        return try? JSONDecoder().decode(OwnerSessionRecord.self, from: data)
    }

    func saveOwnerSession(_ session: OwnerSessionRecord, for relayOrigin: String) throws {
        try writeData(JSONEncoder().encode(session), account: ownerSessionPrefix + relayOrigin)
    }

    func clearOwnerSession(for relayOrigin: String) {
        deleteItem(account: ownerSessionPrefix + relayOrigin)
    }

    func loadBiometricLockEnabled() -> Bool {
        if let data = readData(account: biometricLockAccount), let first = data.first {
            return first != 0
        }
        let defaults = UserDefaults.standard
        if defaults.object(forKey: legacyBiometricDefaultsKey) != nil {
            let legacy = defaults.bool(forKey: legacyBiometricDefaultsKey)
            if (try? saveBiometricLockEnabled(legacy)) != nil {
                defaults.removeObject(forKey: legacyBiometricDefaultsKey)
            }
            return legacy
        }
        return false
    }

    func saveBiometricLockEnabled(_ enabled: Bool) throws {
        try writeData(Data([enabled ? 1 : 0]), account: biometricLockAccount)
    }

    private func readData(account: String) -> Data? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var result: AnyObject?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        guard status == errSecSuccess else {
            return nil
        }
        return result as? Data
    }

    private func writeData(_ data: Data, account: String) throws {
        let matchQuery: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        let updateAttributes: [String: Any] = [
            kSecValueData as String: data,
            kSecAttrAccessible as String: kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
        ]
        var status = SecItemUpdate(matchQuery as CFDictionary, updateAttributes as CFDictionary)
        if status == errSecItemNotFound {
            var addQuery = matchQuery
            addQuery[kSecValueData as String] = data
            addQuery[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
            status = SecItemAdd(addQuery as CFDictionary, nil)
        }
        guard status == errSecSuccess else {
            throw NSError(domain: NSOSStatusErrorDomain, code: Int(status))
        }
    }

    private func deleteItem(account: String) {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        SecItemDelete(query as CFDictionary)
    }
}
