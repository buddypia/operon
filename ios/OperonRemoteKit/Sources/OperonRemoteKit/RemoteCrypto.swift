import CryptoKit
import Foundation

public enum RemoteCryptoConstants {
    public static let protocolVersion = 1
    public static let relayGatePrefix = Data("operon-relay-gate-v1:".utf8)
    public static let relayClientPrefix = Data("operon-relay-client-v1:".utf8)
    public static let e2eeTranscriptPrefix = Data("operon-e2ee-v1\0".utf8)
    public static let clientFinishPrefix = Data("operon-client-finish-v1\0".utf8)
    public static let pairProofPrefix = Data("operon-pair-proof-v1\0".utf8)
    public static let hkdfInfoH2C = Data("operon-h2c-v1".utf8)
    public static let hkdfInfoC2H = Data("operon-c2h-v1".utf8)
    public static let hkdfInfoResume = Data("operon-resume-v1".utf8)
    public static let resumeMixPrefix = Data("operon-resume-mix-v1\0".utf8)
}

public enum RemoteCryptoError: Error, LocalizedError, Equatable {
    case invalidRelayUrl(String)
    case invalidPairingUri(String)
    case invalidChannelId
    case invalidKeyLength(String)
    case unexpectedServerHello
    case hostSignatureVerificationFailed
    case invalidCiphertext
    case replayOrOutOfOrderFrame
    case sequenceOverflow

    public var errorDescription: String? {
        errorDescription(locale: .current)
    }

    public func errorDescription(locale: Locale = .current) -> String {
        switch self {
        case .invalidRelayUrl(let detail):
            return detail
        case .invalidPairingUri(let detail):
            return detail
        case .invalidChannelId:
            return KitL10n.string("チャンネル ID が正しくありません。", locale: locale)
        case .invalidKeyLength:
            // Which field was short means nothing to the person reading it.
            return KitL10n.string("鍵の長さが正しくありません。", locale: locale)
        case .unexpectedServerHello:
            return KitL10n.string("Mac から想定外の応答がありました。", locale: locale)
        case .hostSignatureVerificationFailed:
            return KitL10n.string("Mac の署名を確認できません。もう一度ペアリングしてください。", locale: locale)
        case .invalidCiphertext:
            return KitL10n.string("暗号化されたデータを読み取れません。", locale: locale)
        case .replayOrOutOfOrderFrame:
            return KitL10n.string("順序の合わないデータを受け取りました。", locale: locale)
        case .sequenceOverflow:
            return KitL10n.string("通信シーケンスの上限に達しました。再接続してください。", locale: locale)
        }
    }
}

public struct PairingPayload: Codable, Equatable, Sendable {
    public let v: Int
    public var relay: String
    public var ch: String
    public let hp: String
    public let pc: String
    public let hn: String
}

public enum HandshakeMode: String, Codable, Sendable {
    case pair
    case session
}

public struct ClientHelloMsg: Codable, Equatable, Sendable {
    public let type: String
    public let v: Int
    public let client_id: String
    public let client_pub: String
    public let client_eph_pub: String
    public let client_nonce: String
    public let mode: HandshakeMode
    public let device_name: String?
    /// Pairing: this phone can keep a resume secret. Session: it holds one.
    public var resume: Bool?
}

public struct ServerHelloMsg: Codable, Equatable, Sendable {
    public let type: String
    public let host_eph_pub: String
    public let host_nonce: String
    public let host_sig: String
    /// Pairing only: the Mac keeps the secret this phone offered to keep.
    public var resume: Bool?
}

public struct ClientFinishPayload: Codable, Equatable, Sendable {
    public let client_sig: String
    public let pair_proof: String?
    public let device_name: String?
    /// Pairing only. Encrypted, so the Mac learns here if a relay changed
    /// either hello.
    public var resume: Bool?
}

public struct EncryptedEnvelope: Codable, Equatable, Sendable {
    public let type: String
    public let seq: UInt64
    public let ct: String

    public init(type: String = "enc", seq: UInt64, ct: String) {
        self.type = type
        self.seq = seq
        self.ct = ct
    }
}

public enum RemoteCrypto {
    public static let maxRelayOriginLength = 512
    public static let maxPairingUriLength = 8_192

    public static func sha256Data(_ parts: [Data]) -> Data {
        var hasher = SHA256()
        for part in parts {
            hasher.update(data: part)
        }
        return Data(hasher.finalize())
    }

    public static func sha256Hex(_ parts: [Data]) -> String {
        sha256Data(parts).hexEncodedString()
    }

    public static func isHex64(_ value: String) -> Bool {
        value.range(of: "^[0-9a-fA-F]{64}$", options: .regularExpression) != nil
    }

    public static func pairingGateHash(_ pairingCode32: Data) -> String {
        sha256Hex([RemoteCryptoConstants.relayGatePrefix, pairingCode32])
    }

    public static func clientAllowHash(_ clientPub65: Data) -> String {
        sha256Hex([RemoteCryptoConstants.relayClientPrefix, clientPub65])
    }

    public static func validateRelayOrigin(_ raw: String, locale: Locale = .current) throws -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            .replacingOccurrences(of: "/+$", with: "", options: .regularExpression)
        guard !trimmed.isEmpty,
              trimmed.utf8.count <= maxRelayOriginLength,
              trimmed.rangeOfCharacter(from: .whitespacesAndNewlines) == nil,
              !trimmed.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) })
        else {
            throw RemoteCryptoError.invalidRelayUrl(
                KitL10n.string("リレー URL が正しくありません。", locale: locale)
            )
        }
        guard let url = URL(string: trimmed),
              let scheme = url.scheme?.lowercased(),
              let host = url.host?.lowercased(),
              !host.isEmpty
        else {
            throw RemoteCryptoError.invalidRelayUrl(
                KitL10n.string("リレー URL が正しくありません。", locale: locale)
            )
        }
        let isLoopback = host == "127.0.0.1" || host == "localhost" || host == "::1" || host == "[::1]"
        guard scheme == "https" || (scheme == "http" && isLoopback) else {
            throw RemoteCryptoError.invalidRelayUrl(
                KitL10n.string("リレー URL は https:// で始めてください（ループバックのみ http:// 可）。", locale: locale)
            )
        }
        guard url.user == nil, url.password == nil, url.query == nil, url.fragment == nil else {
            throw RemoteCryptoError.invalidRelayUrl(
                KitL10n.string("リレー URL にユーザー情報・クエリ・# は指定できません。", locale: locale)
            )
        }
        guard url.path.isEmpty || url.path == "/" else {
            throw RemoteCryptoError.invalidRelayUrl(
                KitL10n.string("リレー URL にパスは指定できません。", locale: locale)
            )
        }
        if let port = url.port {
            return "\(scheme)://\(host):\(port)"
        }
        return "\(scheme)://\(host)"
    }

    public static func parsePairingUri(_ uri: String, locale: Locale = .current) throws -> PairingPayload {
        let trimmed = uri.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.utf8.count <= maxPairingUriLength else {
            throw RemoteCryptoError.invalidPairingUri(
                KitL10n.string("ペアリングリンクが正しくありません。", locale: locale)
            )
        }
        guard let hashIdx = trimmed.firstIndex(of: "#") else {
            throw RemoteCryptoError.invalidPairingUri(
                KitL10n.string("ペアリングリンクが正しくありません。", locale: locale)
            )
        }
        let fragment = String(trimmed[trimmed.index(after: hashIdx)...])
        guard fragment.hasPrefix("pair=") else {
            throw RemoteCryptoError.invalidPairingUri(
                KitL10n.string("ペアリングリンクが正しくありません。", locale: locale)
            )
        }
        let encoded = String(fragment.dropFirst("pair=".count))
        let jsonData = try Data(base64UrlEncoded: encoded)
        var payload = try JSONDecoder().decode(PairingPayload.self, from: jsonData)
        guard payload.v == RemoteCryptoConstants.protocolVersion else {
            throw RemoteCryptoError.invalidPairingUri(
                KitL10n.format("対応していないプロトコルのバージョンです（%lld）。", locale: locale, Int64(payload.v))
            )
        }
        payload.relay = try validateRelayOrigin(payload.relay, locale: locale)
        guard isHex64(payload.ch) else {
            throw RemoteCryptoError.invalidChannelId
        }
        payload.ch = payload.ch.lowercased()

        let hpBytes = try Data(base64UrlEncoded: payload.hp)
        guard hpBytes.count == 65, hpBytes.first == 0x04 else {
            throw RemoteCryptoError.invalidKeyLength("Host public key must be 65-byte uncompressed SEC1")
        }
        let pcBytes = try Data(base64UrlEncoded: payload.pc)
        guard pcBytes.count == 32 else {
            throw RemoteCryptoError.invalidKeyLength("Pairing code must be 32 bytes")
        }
        return payload
    }

    public static func computeTranscriptT1(
        channelId: String,
        hostPub65: Data,
        clientId: String,
        clientPub65: Data,
        clientEphPub65: Data,
        clientNonce32: Data,
        hostEphPub65: Data,
        hostNonce32: Data,
        mode: HandshakeMode
    ) -> Data {
        sha256Data([
            RemoteCryptoConstants.e2eeTranscriptPrefix,
            Data(channelId.lowercased().utf8),
            Data([0]),
            hostPub65,
            Data(clientId.lowercased().utf8),
            Data([0]),
            clientPub65,
            clientEphPub65,
            clientNonce32,
            hostEphPub65,
            hostNonce32,
            Data(mode.rawValue.utf8),
        ])
    }

    public static func computeClientFinishMessage(t1: Data) -> Data {
        sha256Data([RemoteCryptoConstants.clientFinishPrefix, t1])
    }

    public static func computePairProof(pairingCode32: Data, t1: Data) -> Data {
        let key = SymmetricKey(data: pairingCode32)
        var mac = HMAC<SHA256>(key: key)
        mac.update(data: RemoteCryptoConstants.pairProofPrefix)
        mac.update(data: t1)
        return Data(mac.finalize())
    }

    /// The secret a pairing leaves on both sides. It depends on the pairing
    /// code, which only the QR code carries, so breaking the P-256 exchange
    /// later does not open a recorded reconnect.
    public static func deriveResumeSecret(t1: Data, sharedSecret32: Data, pairingCode32: Data) -> Data {
        var ikm = Data(sharedSecret32)
        ikm.append(pairingCode32)
        defer { ikm.resetBytes(in: 0..<ikm.count) }
        let secret = HKDF<SHA256>.deriveKey(
            inputKeyMaterial: SymmetricKey(data: ikm),
            salt: t1,
            info: RemoteCryptoConstants.hkdfInfoResume,
            outputByteCount: 32
        )
        return secret.withUnsafeBytes { Data($0) }
    }

    /// What the resume secret adds to one session's keys.
    public static func computeResumeMix(resumeSecret32: Data, t1: Data) -> Data {
        var mac = HMAC<SHA256>(key: SymmetricKey(data: resumeSecret32))
        mac.update(data: RemoteCryptoConstants.resumeMixPrefix)
        mac.update(data: t1)
        return Data(mac.finalize())
    }

    /// `mixedIn32` is the pairing code when pairing, and the resume mix when a
    /// session has one.
    public static func deriveSessionKeys(
        t1: Data,
        sharedSecret32: Data,
        mixedIn32: Data? = nil
    ) -> (kH2c: Data, kC2h: Data) {
        var ikm = Data(sharedSecret32)
        if let mixedIn32 {
            ikm.append(mixedIn32)
        }
        defer {
            if !ikm.isEmpty {
                ikm.resetBytes(in: 0..<ikm.count)
            }
        }
        let inputKey = SymmetricKey(data: ikm)
        let h2c = HKDF<SHA256>.deriveKey(
            inputKeyMaterial: inputKey,
            salt: t1,
            info: RemoteCryptoConstants.hkdfInfoH2C,
            outputByteCount: 32
        )
        let c2h = HKDF<SHA256>.deriveKey(
            inputKeyMaterial: inputKey,
            salt: t1,
            info: RemoteCryptoConstants.hkdfInfoC2H,
            outputByteCount: 32
        )
        return (
            h2c.withUnsafeBytes { Data($0) },
            c2h.withUnsafeBytes { Data($0) }
        )
    }

    public static func randomBytes(_ count: Int) -> Data {
        var bytes = [UInt8](repeating: 0, count: count)
        let status = SecRandomCopyBytes(kSecRandomDefault, count, &bytes)
        if status == errSecSuccess {
            return Data(bytes)
        }
        // Both SecRandomCopyBytes and SystemRandomNumberGenerator draw from the OS CSPRNG.
        var rng = SystemRandomNumberGenerator()
        for idx in 0..<count {
            bytes[idx] = rng.next()
        }
        return Data(bytes)
    }
}

/// Sending and receiving share nothing that changes, so one sender and one
/// receiver may use a session at the same time: `tx…` belongs to whoever
/// encrypts, `nextRxSeq` to whoever decrypts.
public final class E2eeSession: @unchecked Sendable {
    public let channelId: String
    private let txKey: SymmetricKey
    private let rxKey: SymmetricKey
    private let txDirTag: UInt8
    private let txDirLabel: String
    private let rxDirTag: UInt8
    private let rxDirLabel: String
    private(set) public var txSeq: UInt64
    private(set) public var nextRxSeq: UInt64

    private init(
        channelId: String,
        txKey: SymmetricKey,
        rxKey: SymmetricKey,
        txDirTag: UInt8,
        txDirLabel: String,
        rxDirTag: UInt8,
        rxDirLabel: String,
        txSeq: UInt64 = 0,
        nextRxSeq: UInt64 = 0
    ) {
        self.channelId = channelId.lowercased()
        self.txKey = txKey
        self.rxKey = rxKey
        self.txDirTag = txDirTag
        self.txDirLabel = txDirLabel
        self.rxDirTag = rxDirTag
        self.rxDirLabel = rxDirLabel
        self.txSeq = txSeq
        self.nextRxSeq = nextRxSeq
    }

    public static func createClient(channelId: String, kH2c: Data, kC2h: Data, txSeq: UInt64 = 0) -> E2eeSession {
        E2eeSession(
            channelId: channelId,
            txKey: SymmetricKey(data: kC2h),
            rxKey: SymmetricKey(data: kH2c),
            txDirTag: 0x02,
            txDirLabel: "c2h",
            rxDirTag: 0x01,
            rxDirLabel: "h2c",
            txSeq: txSeq,
            nextRxSeq: 0
        )
    }

    public static func createHost(channelId: String, kH2c: Data, kC2h: Data, nextRxSeq: UInt64 = 0) -> E2eeSession {
        E2eeSession(
            channelId: channelId,
            txKey: SymmetricKey(data: kH2c),
            rxKey: SymmetricKey(data: kC2h),
            txDirTag: 0x01,
            txDirLabel: "h2c",
            rxDirTag: 0x02,
            rxDirLabel: "c2h",
            txSeq: 0,
            nextRxSeq: nextRxSeq
        )
    }

    private func buildNonce(dirTag: UInt8, seq: UInt64) throws -> AES.GCM.Nonce {
        var bytes = Data(count: 12)
        bytes[0] = dirTag
        var bigEndianSeq = seq.bigEndian
        withUnsafeBytes(of: &bigEndianSeq) { src in
            bytes.replaceSubrange(4..<12, with: src)
        }
        return try AES.GCM.Nonce(data: bytes)
    }

    private func buildAad(dirLabel: String, seq: UInt64) -> Data {
        Data("operon-v1:\(dirLabel):\(channelId):\(seq)".utf8)
    }

    public func encryptData(_ plaintext: Data) throws -> EncryptedEnvelope {
        guard txSeq < UInt64.max else {
            throw RemoteCryptoError.sequenceOverflow
        }
        let seq = txSeq
        let nonce = try buildNonce(dirTag: txDirTag, seq: seq)
        let aad = buildAad(dirLabel: txDirLabel, seq: seq)
        let sealed = try AES.GCM.seal(plaintext, using: txKey, nonce: nonce, authenticating: aad)
        var combined = Data(sealed.ciphertext)
        combined.append(sealed.tag)
        txSeq += 1
        return EncryptedEnvelope(seq: seq, ct: combined.base64UrlEncodedString())
    }

    public func encryptJSON<T: Encodable>(_ value: T) throws -> EncryptedEnvelope {
        let encoded = try JSONEncoder().encode(value)
        return try encryptData(encoded)
    }

    public func decryptData(_ envelope: EncryptedEnvelope) throws -> Data {
        guard envelope.type == "enc" else {
            throw RemoteCryptoError.replayOrOutOfOrderFrame
        }
        return try decryptData(seq: envelope.seq) { try Data(base64UrlEncoded: envelope.ct) }
    }

    /// `sealed` is read only once the sequence number is known to be new.
    func decryptData(seq: UInt64, sealed: () throws -> Data) throws -> Data {
        guard seq >= nextRxSeq else {
            throw RemoteCryptoError.replayOrOutOfOrderFrame
        }
        guard seq < UInt64.max else {
            throw RemoteCryptoError.sequenceOverflow
        }
        let raw = try sealed()
        guard raw.count >= 16 else {
            throw RemoteCryptoError.invalidCiphertext
        }
        let ciphertext = raw.prefix(raw.count - 16)
        let tag = raw.suffix(16)
        let nonce = try buildNonce(dirTag: rxDirTag, seq: seq)
        let aad = buildAad(dirLabel: rxDirLabel, seq: seq)
        let sealedBox = try AES.GCM.SealedBox(nonce: nonce, ciphertext: ciphertext, tag: tag)
        let plaintext = try AES.GCM.open(sealedBox, using: rxKey, authenticating: aad)
        nextRxSeq = seq + 1
        return plaintext
    }

    public func decryptJSON<T: Decodable>(_ envelope: EncryptedEnvelope, as type: T.Type) throws -> T {
        let plaintext = try decryptData(envelope)
        return try JSONDecoder().decode(type, from: plaintext)
    }
}

public struct ClientHandshake {
    public let channelId: String
    public let hostPub65: Data
    public let clientId: String
    private let clientPrivateKey: P256.Signing.PrivateKey
    public let clientPub65: Data
    public let mode: HandshakeMode
    public let pairingCode32: Data?
    private let resumeSecret32: Data?
    public let deviceName: String
    private let ephemeralKey: P256.KeyAgreement.PrivateKey
    public let clientEphPub65: Data
    public let clientNonce32: Data
    public let hello: ClientHelloMsg

    public static func start(
        channelId: String,
        hostPub65: Data,
        clientId: String,
        clientPrivateKey: P256.Signing.PrivateKey,
        mode: HandshakeMode,
        pairingCode32: Data? = nil,
        resumeSecret32: Data? = nil,
        deviceName: String = "iPhone",
        ephemeralKey: P256.KeyAgreement.PrivateKey = P256.KeyAgreement.PrivateKey(),
        clientNonce32: Data? = nil
    ) throws -> ClientHandshake {
        let normalizedChannelId = channelId.lowercased()
        let normalizedClientId = clientId.lowercased()
        guard RemoteCrypto.isHex64(normalizedChannelId) else {
            throw RemoteCryptoError.invalidChannelId
        }
        guard hostPub65.count == 65, hostPub65.first == 0x04 else {
            throw RemoteCryptoError.invalidKeyLength("Host public key must be 65 bytes")
        }
        let clientPub65 = clientPrivateKey.publicKey.x963Representation
        let clientEphPub65 = ephemeralKey.publicKey.x963Representation
        let nonce32 = clientNonce32 ?? RemoteCrypto.randomBytes(32)
        guard nonce32.count == 32 else {
            throw RemoteCryptoError.invalidKeyLength("Client nonce must be 32 bytes")
        }
        guard resumeSecret32 == nil || resumeSecret32?.count == 32 else {
            throw RemoteCryptoError.invalidKeyLength("Resume secret must be 32 bytes")
        }
        let hello = ClientHelloMsg(
            type: "hello",
            v: RemoteCryptoConstants.protocolVersion,
            client_id: normalizedClientId,
            client_pub: clientPub65.base64UrlEncodedString(),
            client_eph_pub: clientEphPub65.base64UrlEncodedString(),
            client_nonce: nonce32.base64UrlEncodedString(),
            mode: mode,
            device_name: deviceName,
            resume: mode == .pair || resumeSecret32 != nil ? true : nil
        )
        return ClientHandshake(
            channelId: normalizedChannelId,
            hostPub65: hostPub65,
            clientId: normalizedClientId,
            clientPrivateKey: clientPrivateKey,
            clientPub65: clientPub65,
            mode: mode,
            pairingCode32: pairingCode32,
            resumeSecret32: mode == .session ? resumeSecret32 : nil,
            deviceName: deviceName,
            ephemeralKey: ephemeralKey,
            clientEphPub65: clientEphPub65,
            clientNonce32: nonce32,
            hello: hello
        )
    }

    /// `resumeSecret` is what a pairing leaves to keep, or nil when the Mac is
    /// too old to keep its half.
    public func finish(
        _ serverHello: ServerHelloMsg
    ) throws -> (finishEnvelope: EncryptedEnvelope, session: E2eeSession, resumeSecret: Data?) {
        guard serverHello.type == "server_hello" else {
            throw RemoteCryptoError.unexpectedServerHello
        }
        let hostEphPub65 = try Data(base64UrlEncoded: serverHello.host_eph_pub)
        let hostNonce32 = try Data(base64UrlEncoded: serverHello.host_nonce)
        let hostSig64 = try Data(base64UrlEncoded: serverHello.host_sig)
        guard hostEphPub65.count == 65, hostEphPub65.first == 0x04,
              hostNonce32.count == 32, hostSig64.count == 64
        else {
            throw RemoteCryptoError.invalidKeyLength("Invalid server_hello key or nonce length")
        }

        let t1 = RemoteCrypto.computeTranscriptT1(
            channelId: channelId,
            hostPub65: hostPub65,
            clientId: clientId,
            clientPub65: clientPub65,
            clientEphPub65: clientEphPub65,
            clientNonce32: clientNonce32,
            hostEphPub65: hostEphPub65,
            hostNonce32: hostNonce32,
            mode: mode
        )

        let hostVerifyKey = try P256.Signing.PublicKey(x963Representation: hostPub65)
        let hostSig = try P256.Signing.ECDSASignature(rawRepresentation: hostSig64)
        guard hostVerifyKey.isValidSignature(hostSig, for: t1) else {
            throw RemoteCryptoError.hostSignatureVerificationFailed
        }

        let peerEphPub = try P256.KeyAgreement.PublicKey(x963Representation: hostEphPub65)
        let sharedSecret = try ephemeralKey.sharedSecretFromKeyAgreement(with: peerEphPub)
        var sharedSecret32 = sharedSecret.withUnsafeBytes { Data($0) }
        let resumeMix = resumeSecret32.map { RemoteCrypto.computeResumeMix(resumeSecret32: $0, t1: t1) }
        var (kH2c, kC2h) = RemoteCrypto.deriveSessionKeys(
            t1: t1,
            sharedSecret32: sharedSecret32,
            mixedIn32: mode == .pair ? pairingCode32 : resumeMix
        )
        defer {
            if !sharedSecret32.isEmpty { sharedSecret32.resetBytes(in: 0..<sharedSecret32.count) }
            if !kH2c.isEmpty { kH2c.resetBytes(in: 0..<kH2c.count) }
            if !kC2h.isEmpty { kC2h.resetBytes(in: 0..<kC2h.count) }
        }

        let session = E2eeSession.createClient(channelId: channelId, kH2c: kH2c, kC2h: kC2h, txSeq: 0)
        let finishMsg = RemoteCrypto.computeClientFinishMessage(t1: t1)
        let clientSig = try clientPrivateKey.signature(for: finishMsg).rawRepresentation
        let pairProofB64: String? = if mode == .pair, let code = pairingCode32 {
            RemoteCrypto.computePairProof(pairingCode32: code, t1: t1).base64UrlEncodedString()
        } else {
            nil
        }

        let newResumeSecret: Data? = if mode == .pair, serverHello.resume == true, let code = pairingCode32 {
            RemoteCrypto.deriveResumeSecret(t1: t1, sharedSecret32: sharedSecret32, pairingCode32: code)
        } else {
            nil
        }

        let finishPayload = ClientFinishPayload(
            client_sig: clientSig.base64UrlEncodedString(),
            pair_proof: pairProofB64,
            device_name: deviceName,
            resume: mode == .pair ? newResumeSecret != nil : nil
        )
        let finishEnvelope = try session.encryptJSON(finishPayload)
        return (finishEnvelope, session, newResumeSecret)
    }
}
