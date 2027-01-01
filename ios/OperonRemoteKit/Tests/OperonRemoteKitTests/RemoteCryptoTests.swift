import CryptoKit
import XCTest
@testable import OperonRemoteKit

final class RemoteCryptoTests: XCTestCase {
    func testCrossLanguageDeterministicVectors() throws {
        let channelId = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        let clientId = "00112233-4455-6677-8899-aabbccddeeff"

        let hostSignSk = try P256.Signing.PrivateKey(rawRepresentation: Data(repeating: 0x11, count: 32))
        let clientSignSk = try P256.Signing.PrivateKey(rawRepresentation: Data(repeating: 0x22, count: 32))
        let hostEphSk = try P256.KeyAgreement.PrivateKey(rawRepresentation: Data(repeating: 0x33, count: 32))
        let clientEphSk = try P256.KeyAgreement.PrivateKey(rawRepresentation: Data(repeating: 0x44, count: 32))

        let hostNonce = Data(repeating: 0x55, count: 32)
        let clientNonce = Data(repeating: 0x66, count: 32)
        let pairingCode = Data(repeating: 0x77, count: 32)

        let hostPub = hostSignSk.publicKey.x963Representation
        let clientPub = clientSignSk.publicKey.x963Representation
        let hostEphPub = hostEphSk.publicKey.x963Representation
        let clientEphPub = clientEphSk.publicKey.x963Representation

        XCTAssertEqual(
            hostPub.hexEncodedString(),
            "040217e617f0b6443928278f96999e69a23a4f2c152bdf6d6cdf66e5b80282d4ed194a7debcb97712d2dda3ca85aa8765a56f45fc758599652f2897c65306e5794"
        )
        XCTAssertEqual(
            clientPub.hexEncodedString(),
            "04d65a93977caa3d1b081852ff57a79e465f1660577304baead505dd3a48589cf350185e895372df6221ea3a137557e473fddb6755f05bd507c3c533fce9c91285"
        )
        XCTAssertEqual(
            hostEphPub.hexEncodedString(),
            "0451a7580833898ea1b183cbd7350a4099078c6ef1c1e18e970cd7683035f25e7d0110522712b0b5a7cff081685486984a94e6831edac46e7360fa9d834a7a81a1"
        )
        XCTAssertEqual(
            clientEphPub.hexEncodedString(),
            "045b36890dacbd7c9a96bb74a1ee28b3d2d75b72e09a20ef25cf8e6fd8a9f0350d0e14bed8d4682a34d83538bdff5b96e89a6666ec0db5745d02fa1210072df75a"
        )

        XCTAssertEqual(
            RemoteCrypto.pairingGateHash(pairingCode),
            "455be2f17e994f8bc4db05eea47c11171c008b96add71e99816f66a7f2db1de6"
        )
        XCTAssertEqual(
            RemoteCrypto.clientAllowHash(clientPub),
            "0e3a51fa29447398bc5a4fdc8c606e24827209747aefbb0d59bcfc836f5e6eb2"
        )

        let shared = try clientEphSk.sharedSecretFromKeyAgreement(
            with: try P256.KeyAgreement.PublicKey(x963Representation: hostEphPub)
        )
        let sharedBytes = shared.withUnsafeBytes { Data($0) }
        XCTAssertEqual(
            sharedBytes.hexEncodedString(),
            "5238f9f956812e75918895390fa057a2063aa66d4d5eefbe6ecdcf78342d2922"
        )

        let t1 = RemoteCrypto.computeTranscriptT1(
            channelId: channelId,
            hostPub65: hostPub,
            clientId: clientId,
            clientPub65: clientPub,
            clientEphPub65: clientEphPub,
            clientNonce32: clientNonce,
            hostEphPub65: hostEphPub,
            hostNonce32: hostNonce,
            mode: .pair
        )
        XCTAssertEqual(
            t1.hexEncodedString(),
            "2462eafcbfe7930e4db9a17d4a4d9b2f4482892c93505850ab47a6d22ff0b52d"
        )

        let finishMsg = RemoteCrypto.computeClientFinishMessage(t1: t1)
        XCTAssertEqual(
            finishMsg.hexEncodedString(),
            "f159c99a9a56a3b448809d949761a6cbd2468cbbfd3104f7c28034c95f01af85"
        )

        let pairProof = RemoteCrypto.computePairProof(pairingCode32: pairingCode, t1: t1)
        XCTAssertEqual(
            pairProof.hexEncodedString(),
            "8e96e864bb79cd23e9ea98201f1945fbfe86525c83371ffc3be8283959c6fa42"
        )

        let (kH2c, kC2h) = RemoteCrypto.deriveSessionKeys(
            t1: t1,
            sharedSecret32: sharedBytes,
            mixedIn32: pairingCode
        )
        XCTAssertEqual(
            kH2c.hexEncodedString(),
            "63b3102d2ec02398b06b9c6333d8a3a6db49215866eebca0fce860ee2e887851"
        )
        XCTAssertEqual(
            kC2h.hexEncodedString(),
            "f4c1f8ebc1edffd6b747c5ddd5cd10fe9984e4dd21f07de4145a11cd1a6224df"
        )

        let hostSession = E2eeSession.createHost(channelId: channelId, kH2c: kH2c, kC2h: kC2h)
        let clientSession = E2eeSession.createClient(channelId: channelId, kH2c: kH2c, kC2h: kC2h)
        let env = try hostSession.encryptData(Data("operon-vector-v1".utf8))
        let ctBytes = try Data(base64UrlEncoded: env.ct)
        XCTAssertEqual(
            ctBytes.hexEncodedString(),
            "aff3424467db0c0c329a53cd95ac5804c0eac9bd7fe0093b09c987931639231c"
        )
        let decrypted = try clientSession.decryptData(env)
        XCTAssertEqual(String(data: decrypted, encoding: .utf8), "operon-vector-v1")
    }

    /// The numbers of change 459, as in src/tests.rs and crypto.test.mjs.
    func testResumeVectorsMatchTheMac() throws {
        let hostEphSk = try P256.KeyAgreement.PrivateKey(rawRepresentation: Data(repeating: 0x33, count: 32))
        let clientEphSk = try P256.KeyAgreement.PrivateKey(rawRepresentation: Data(repeating: 0x44, count: 32))
        let hostSignSk = try P256.Signing.PrivateKey(rawRepresentation: Data(repeating: 0x11, count: 32))
        let clientSignSk = try P256.Signing.PrivateKey(rawRepresentation: Data(repeating: 0x22, count: 32))
        func transcript(_ mode: HandshakeMode) -> Data {
            RemoteCrypto.computeTranscriptT1(
                channelId: String(repeating: "0123456789abcdef", count: 4),
                hostPub65: hostSignSk.publicKey.x963Representation,
                clientId: "00112233-4455-6677-8899-aabbccddeeff",
                clientPub65: clientSignSk.publicKey.x963Representation,
                clientEphPub65: clientEphSk.publicKey.x963Representation,
                clientNonce32: Data(repeating: 0x66, count: 32),
                hostEphPub65: hostEphSk.publicKey.x963Representation,
                hostNonce32: Data(repeating: 0x55, count: 32),
                mode: mode
            )
        }
        let shared = try clientEphSk.sharedSecretFromKeyAgreement(with: hostEphSk.publicKey)
            .withUnsafeBytes { Data($0) }

        let secret = RemoteCrypto.deriveResumeSecret(
            t1: transcript(.pair),
            sharedSecret32: shared,
            pairingCode32: Data(repeating: 0x77, count: 32)
        )
        XCTAssertEqual(
            secret.hexEncodedString(),
            "3f558fc2b608b26ee005b84b8f147c057d5d37ccfd481e4f93d3c25becb9e098"
        )
        let mix = RemoteCrypto.computeResumeMix(resumeSecret32: secret, t1: transcript(.session))
        XCTAssertEqual(
            mix.hexEncodedString(),
            "fa75002878bf27acf636e620f2d3dfd70fe0d1e2bf542f041cec7e0e3fd46b16"
        )
        let (kH2c, kC2h) = RemoteCrypto.deriveSessionKeys(
            t1: transcript(.session),
            sharedSecret32: shared,
            mixedIn32: mix
        )
        XCTAssertEqual(
            kH2c.hexEncodedString(),
            "b4ea3aa481988edd65e6424a277975bf68478453432e2883e0cc21e836c67025"
        )
        XCTAssertEqual(
            kC2h.hexEncodedString(),
            "6674272849f93f50ee0b1f9ec6e645a57f43e7bdb18face7995f574f52ba768a"
        )
    }

    /// The Mac's half of one handshake: what the phone keeps, and what its
    /// encrypted finish said.
    private func connect(
        mode: HandshakeMode,
        code: Data? = nil,
        held: Data? = nil,
        macAnswers: Bool? = nil
    ) throws -> (hello: ClientHelloMsg, finish: ClientFinishPayload, kept: Data?) {
        let channelId = String(repeating: "ab", count: 32)
        let hostSignSk = P256.Signing.PrivateKey()
        let hostEphSk = P256.KeyAgreement.PrivateKey()
        let hostNonce = RemoteCrypto.randomBytes(32)
        let handshake = try ClientHandshake.start(
            channelId: channelId,
            hostPub65: hostSignSk.publicKey.x963Representation,
            clientId: UUID().uuidString,
            clientPrivateKey: P256.Signing.PrivateKey(),
            mode: mode,
            pairingCode32: code,
            resumeSecret32: held
        )
        let t1 = RemoteCrypto.computeTranscriptT1(
            channelId: channelId,
            hostPub65: hostSignSk.publicKey.x963Representation,
            clientId: handshake.clientId,
            clientPub65: handshake.clientPub65,
            clientEphPub65: handshake.clientEphPub65,
            clientNonce32: handshake.clientNonce32,
            hostEphPub65: hostEphSk.publicKey.x963Representation,
            hostNonce32: hostNonce,
            mode: mode
        )
        let (envelope, _, kept) = try handshake.finish(ServerHelloMsg(
            type: "server_hello",
            host_eph_pub: hostEphSk.publicKey.x963Representation.base64UrlEncodedString(),
            host_nonce: hostNonce.base64UrlEncodedString(),
            host_sig: try hostSignSk.signature(for: t1).rawRepresentation.base64UrlEncodedString(),
            resume: macAnswers
        ))
        let shared = try hostEphSk.sharedSecretFromKeyAgreement(
            with: P256.KeyAgreement.PublicKey(x963Representation: handshake.clientEphPub65)
        ).withUnsafeBytes { Data($0) }
        let mixedIn = code ?? held.map { RemoteCrypto.computeResumeMix(resumeSecret32: $0, t1: t1) }
        let (kH2c, kC2h) = RemoteCrypto.deriveSessionKeys(t1: t1, sharedSecret32: shared, mixedIn32: mixedIn)
        let mac = E2eeSession.createHost(channelId: channelId, kH2c: kH2c, kC2h: kC2h)
        if let kept, let code {
            XCTAssertEqual(
                kept,
                RemoteCrypto.deriveResumeSecret(t1: t1, sharedSecret32: shared, pairingCode32: code)
            )
        }
        return (handshake.hello, try mac.decryptJSON(envelope, as: ClientFinishPayload.self), kept)
    }

    func testAPairingLeavesASecretThatTheNextSessionUses() throws {
        let paired = try connect(mode: .pair, code: RemoteCrypto.randomBytes(32), macAnswers: true)
        XCTAssertEqual(paired.hello.resume, true)
        XCTAssertEqual(paired.finish.resume, true)
        let secret = try XCTUnwrap(paired.kept)

        let session = try connect(mode: .session, held: secret)
        XCTAssertEqual(session.hello.resume, true)
        XCTAssertNil(session.finish.resume)
        XCTAssertNil(session.kept)
    }

    func testAnOlderMacLeavesNoSecretAndNothingNewOnTheWire() throws {
        let paired = try connect(mode: .pair, code: RemoteCrypto.randomBytes(32))
        XCTAssertNil(paired.kept)
        XCTAssertEqual(paired.finish.resume, false)

        let session = try connect(mode: .session)
        let wire = String(decoding: try JSONEncoder().encode(session.hello), as: UTF8.self)
        XCTAssertFalse(wire.contains("resume"), wire)
        XCTAssertThrowsError(try connect(mode: .session, held: Data([1, 2, 3])))
    }

    func testThreeFlightHandshakeRoundtripAndReplayTamperGuards() throws {
        let channelId = String(repeating: "ab", count: 32)
        let clientId = UUID().uuidString.lowercased()
        let hostSignSk = P256.Signing.PrivateKey()
        let clientSignSk = P256.Signing.PrivateKey()
        let hostEphSk = P256.KeyAgreement.PrivateKey()
        let hostNonce = RemoteCrypto.randomBytes(32)
        let pairingCode = RemoteCrypto.randomBytes(32)

        let handshake = try ClientHandshake.start(
            channelId: channelId,
            hostPub65: hostSignSk.publicKey.x963Representation,
            clientId: clientId,
            clientPrivateKey: clientSignSk,
            mode: .pair,
            pairingCode32: pairingCode,
            deviceName: "Test iPhone"
        )

        let t1 = RemoteCrypto.computeTranscriptT1(
            channelId: channelId,
            hostPub65: hostSignSk.publicKey.x963Representation,
            clientId: clientId,
            clientPub65: handshake.clientPub65,
            clientEphPub65: handshake.clientEphPub65,
            clientNonce32: handshake.clientNonce32,
            hostEphPub65: hostEphSk.publicKey.x963Representation,
            hostNonce32: hostNonce,
            mode: .pair
        )
        let hostSig = try hostSignSk.signature(for: t1).rawRepresentation
        let serverHello = ServerHelloMsg(
            type: "server_hello",
            host_eph_pub: hostEphSk.publicKey.x963Representation.base64UrlEncodedString(),
            host_nonce: hostNonce.base64UrlEncodedString(),
            host_sig: hostSig.base64UrlEncodedString()
        )

        let (finishEnv, clientSession, _) = try handshake.finish(serverHello)

        let shared = try hostEphSk.sharedSecretFromKeyAgreement(
            with: try P256.KeyAgreement.PublicKey(x963Representation: handshake.clientEphPub65)
        )
        let (kH2c, kC2h) = RemoteCrypto.deriveSessionKeys(
            t1: t1,
            sharedSecret32: shared.withUnsafeBytes { Data($0) },
            mixedIn32: pairingCode
        )
        let hostSession = E2eeSession.createHost(channelId: channelId, kH2c: kH2c, kC2h: kC2h)

        let finish = try hostSession.decryptJSON(finishEnv, as: ClientFinishPayload.self)
        XCTAssertEqual(finish.device_name, "Test iPhone")
        XCTAssertEqual(
            finish.pair_proof,
            RemoteCrypto.computePairProof(pairingCode32: pairingCode, t1: t1).base64UrlEncodedString()
        )

        // Replay must fail
        XCTAssertThrowsError(try hostSession.decryptJSON(finishEnv, as: ClientFinishPayload.self))

        // Direction swap must fail (host decrypting host-originated envelope)
        let hostFrame = try hostSession.encryptJSON(RemoteEvent.pong(ts: 42))
        XCTAssertThrowsError(try hostSession.decryptJSON(hostFrame, as: RemoteEvent.self))

        // Tamper must fail
        var tamperedCt = try Data(base64UrlEncoded: hostFrame.ct)
        tamperedCt[0] ^= 0xff
        let tampered = EncryptedEnvelope(seq: hostFrame.seq, ct: tamperedCt.base64UrlEncodedString())
        XCTAssertThrowsError(try clientSession.decryptJSON(tampered, as: RemoteEvent.self))

        // Unmodified hostFrame succeeds
        let event = try clientSession.decryptJSON(hostFrame, as: RemoteEvent.self)
        XCTAssertEqual(event, RemoteEvent.pong(ts: 42))
    }

    func testParsePairingUri() throws {
        let ch = String(repeating: "ef", count: 32)
        let hp = P256.Signing.PrivateKey().publicKey.x963Representation.base64UrlEncodedString()
        let pc = Data(repeating: 0x12, count: 32).base64UrlEncodedString()
        let payload = PairingPayload(
            v: 1,
            relay: "https://relay.example.workers.dev",
            ch: ch,
            hp: hp,
            pc: pc,
            hn: "My Mac"
        )
        let encoded = try JSONEncoder().encode(payload).base64UrlEncodedString()
        let parsed = try RemoteCrypto.parsePairingUri(
            "https://relay.example.workers.dev/#pair=\(encoded)"
        )
        XCTAssertEqual(parsed, payload)

        XCTAssertThrowsError(try RemoteCrypto.parsePairingUri("https://relay.example.com/pair"))
        let badPayload = PairingPayload(
            v: 1,
            relay: "http://evil.example.com",
            ch: ch,
            hp: hp,
            pc: pc,
            hn: "Mac"
        )
        let badEncoded = try JSONEncoder().encode(badPayload).base64UrlEncodedString()
        XCTAssertThrowsError(try RemoteCrypto.parsePairingUri("https://relay.example.com/#pair=\(badEncoded)"))
    }

    func testRemoteCommandAndEventCodableRoundtrip() throws {
        let cmd = RemoteCommand.sendApproval(requestId: "req-1", sessionId: "00112233-4455-6677-8899-aabbccddeeff", action: .approve)
        let cmdData = try JSONEncoder().encode(cmd)
        let cmdJson = try XCTUnwrap(JSONSerialization.jsonObject(with: cmdData) as? [String: Any])
        XCTAssertEqual(cmdJson["type"] as? String, "send_approval")
        XCTAssertEqual(cmdJson["action"] as? String, "approve")
        let decodedCmd = try JSONDecoder().decode(RemoteCommand.self, from: cmdData)
        XCTAssertEqual(decodedCmd, cmd)

        let ev = RemoteEvent.welcome(
            hostId: "11111111-2222-3333-4444-555555555555",
            hostName: "Studio Mac",
            permissionMode: .chatAndApprove,
            protocolVersion: 1
        )
        let evData = try JSONEncoder().encode(ev)
        let evJson = try XCTUnwrap(JSONSerialization.jsonObject(with: evData) as? [String: Any])
        XCTAssertEqual(evJson["type"] as? String, "welcome")
        XCTAssertEqual(evJson["permission_mode"] as? String, "chat_and_approve")
        let decodedEv = try JSONDecoder().decode(RemoteEvent.self, from: evData)
        XCTAssertEqual(decodedEv, ev)
    }

    func testSetSessionArchivedCommandAndSnapshotArchivedFlag() throws {
        let cmd = RemoteCommand.setSessionArchived(
            requestId: "req-arch-1",
            sessionId: "00112233-4455-6677-8899-AABBCCDDEEFF",
            archived: true
        )
        let cmdData = try JSONEncoder().encode(cmd)
        let cmdJson = try XCTUnwrap(JSONSerialization.jsonObject(with: cmdData) as? [String: Any])
        XCTAssertEqual(cmdJson["type"] as? String, "set_session_archived")
        XCTAssertEqual(cmdJson["session_id"] as? String, "00112233-4455-6677-8899-aabbccddeeff")
        XCTAssertEqual(cmdJson["archived"] as? Bool, true)
        let decodedCmd = try JSONDecoder().decode(RemoteCommand.self, from: cmdData)
        XCTAssertEqual(
            decodedCmd,
            .setSessionArchived(
                requestId: "req-arch-1",
                sessionId: "00112233-4455-6677-8899-aabbccddeeff",
                archived: true
            )
        )

        let legacyJson = Data("""
        {"id":"1","project_id":"p1","name":"s1","agent":"terminal","branch":null,"state":"idle"}
        """.utf8)
        let legacyEntry = try JSONDecoder().decode(RemoteSessionEntry.self, from: legacyJson)
        XCTAssertFalse(legacyEntry.archived)

        let archivedJson = Data("""
        {"id":"2","project_id":"p1","name":"s2","agent":"claude","branch":null,"state":"idle","archived":true}
        """.utf8)
        let archivedEntry = try JSONDecoder().decode(RemoteSessionEntry.self, from: archivedJson)
        XCTAssertTrue(archivedEntry.archived)
    }

    func testRemoteCryptoAndBase64Localization() {
        let ja = Locale(identifier: "ja")
        let en = Locale(identifier: "en")
        let ko = Locale(identifier: "ko")

        XCTAssertEqual(RemoteCryptoError.invalidChannelId.errorDescription(locale: ja), "チャンネル ID が正しくありません。")
        XCTAssertEqual(RemoteCryptoError.invalidChannelId.errorDescription(locale: en), "The channel ID is not valid.")
        XCTAssertEqual(RemoteCryptoError.invalidChannelId.errorDescription(locale: ko), "채널 ID가 올바르지 않습니다.")
        XCTAssertEqual(
            RemoteCryptoError.hostSignatureVerificationFailed.errorDescription(locale: en),
            "Could not verify your Mac's signature. Pair again."
        )
        XCTAssertEqual(
            RemoteCryptoError.replayOrOutOfOrderFrame.errorDescription(locale: ko),
            "순서가 맞지 않는 데이터를 받았습니다."
        )

        XCTAssertEqual(EncodingError.invalidBase64Url.errorDescription(locale: ja), "データの形式が正しくありません。")
        XCTAssertEqual(EncodingError.invalidBase64Url.errorDescription(locale: en), "The data format is not valid.")
        XCTAssertEqual(EncodingError.invalidHex.errorDescription(locale: ko), "데이터 형식이 올바르지 않습니다.")

        XCTAssertThrowsError(try RemoteCrypto.validateRelayOrigin("http://relay.example.com", locale: en)) { error in
            XCTAssertEqual(
                error.localizedDescription,
                "The relay URL must start with https:// (http:// is allowed only for loopback)."
            )
        }
        XCTAssertThrowsError(try RemoteCrypto.parsePairingUri("https://relay.example.com/no-hash", locale: ko)) { error in
            XCTAssertEqual(error.localizedDescription, "페어링 링크가 올바르지 않습니다.")
        }
    }
}
