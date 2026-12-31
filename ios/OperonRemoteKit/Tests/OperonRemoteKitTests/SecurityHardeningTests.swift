import CryptoKit
import Foundation
import XCTest
@testable import OperonRemoteKit

private final class RedirectStubURLProtocol: URLProtocol, @unchecked Sendable {
    override class func canInit(with request: URLRequest) -> Bool {
        true
    }

    override class func canonicalRequest(for request: URLRequest) -> URLRequest {
        request
    }

    override func startLoading() {
        guard let url = request.url else {
            client?.urlProtocol(self, didFailWithError: URLError(.badURL))
            return
        }
        if url.host == "redirect-target.example" {
            client?.urlProtocol(self, didFailWithError: URLError(.cannotLoadFromNetwork))
            return
        }
        let response = HTTPURLResponse(
            url: url,
            statusCode: 302,
            httpVersion: "HTTP/1.1",
            headerFields: ["Location": "https://redirect-target.example/steal"]
        )!
        client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        client?.urlProtocolDidFinishLoading(self)
    }

    override func stopLoading() {}
}

final class SecurityHardeningTests: XCTestCase {
    func testValidateRelayOriginRejectsPathsCredentialsAndOversize() throws {
        XCTAssertEqual(
            try RemoteCrypto.validateRelayOrigin("https://relay.example.workers.dev"),
            "https://relay.example.workers.dev"
        )
        XCTAssertEqual(
            try RemoteCrypto.validateRelayOrigin("https://relay.example.workers.dev/"),
            "https://relay.example.workers.dev"
        )
        XCTAssertEqual(
            try RemoteCrypto.validateRelayOrigin("http://127.0.0.1:8787"),
            "http://127.0.0.1:8787"
        )

        XCTAssertThrowsError(try RemoteCrypto.validateRelayOrigin("https://relay.example.workers.dev/api"))
        XCTAssertThrowsError(try RemoteCrypto.validateRelayOrigin("https://user:pass@" + "relay.example.workers.dev"))
        XCTAssertThrowsError(try RemoteCrypto.validateRelayOrigin("https://relay.example.workers.dev?a=1"))
        XCTAssertThrowsError(try RemoteCrypto.validateRelayOrigin("http://relay.example.workers.dev"))
        XCTAssertThrowsError(try RemoteCrypto.validateRelayOrigin("https://relay.example.workers.dev\r\nX-Injected: 1"))
        XCTAssertThrowsError(try RemoteCrypto.validateRelayOrigin("https://" + String(repeating: "a", count: 520) + ".example"))
    }

    func testParsePairingUriRejectsOversizedPayload() {
        let ch = String(repeating: "ef", count: 32)
        let hp = P256.Signing.PrivateKey().publicKey.x963Representation.base64UrlEncodedString()
        let pc = Data(repeating: 0x12, count: 32).base64UrlEncodedString()
        let oversizedName = String(repeating: "x", count: 9_000)
        let json = """
        {"v":1,"relay":"https://relay.example.workers.dev","ch":"\(ch)","hp":"\(hp)","pc":"\(pc)","hn":"\(oversizedName)"}
        """
        let uri = "https://relay.example.workers.dev/#pair=\(Data(json.utf8).base64UrlEncodedString())"
        XCTAssertThrowsError(try RemoteCrypto.parsePairingUri(uri))
    }

    func testAuthClientValidatesOriginPasswordLengthAndBlocksRedirects() async {
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [RedirectStubURLProtocol.self]
        let session = URLSession(configuration: config, delegate: RelayNoRedirectDelegate(), delegateQueue: nil)
        let ja = Locale(identifier: "ja")
        let en = Locale(identifier: "en")
        let ko = Locale(identifier: "ko")
        let client = RelayAuthClient(session: session, locale: ja)

        do {
            _ = try await client.fetchStatus(relayOrigin: "http://evil.example", bearerToken: "secret")
            XCTFail("Expected invalidUrl for insecure origin")
        } catch let error as RelayAuthError {
            XCTAssertEqual(error, .invalidUrl)
        } catch {
            XCTFail("Unexpected error: \(error)")
        }

        do {
            _ = try await client.login(
                relayOrigin: "https://relay.example.workers.dev",
                password: String(repeating: "p", count: RelayAuthClient.maxPasswordLength + 1)
            )
            XCTFail("Expected invalidPassword for oversized password")
        } catch let error as RelayAuthError {
            guard case .invalidPassword(let msg) = error else {
                XCTFail("Unexpected RelayAuthError: \(error)")
                return
            }
            XCTAssertEqual(msg, "パスワードの長さが正しくありません。")
        } catch {
            XCTFail("Unexpected error: \(error)")
        }

        do {
            _ = try await client.fetchStatus(
                relayOrigin: "https://relay.example.workers.dev",
                bearerToken: "bearer-should-not-redirect"
            )
            XCTFail("Expected redirect refusal")
        } catch let error as RelayAuthError {
            XCTAssertEqual(error, .serverError("リレーが別の URL へ転送しようとしたため、中止しました。"))
        } catch {
            XCTFail("Unexpected error: \(error)")
        }

        do {
            _ = try await client.fetchStatus(
                relayOrigin: "https://relay.example.workers.dev",
                bearerToken: "bearer-should-not-redirect",
                locale: en
            )
            XCTFail("Expected redirect refusal")
        } catch let error as RelayAuthError {
            XCTAssertEqual(error, .serverError("Aborted because the relay tried to redirect to another URL."))
        } catch {
            XCTFail("Unexpected error: \(error)")
        }

        do {
            _ = try await client.fetchStatus(
                relayOrigin: "https://relay.example.workers.dev",
                bearerToken: "bearer-should-not-redirect",
                locale: ko
            )
            XCTFail("Expected redirect refusal")
        } catch let error as RelayAuthError {
            XCTAssertEqual(error, .serverError("릴레이가 다른 URL로 리디렉션하려고 해서 중단했습니다."))
        } catch {
            XCTFail("Unexpected error: \(error)")
        }

        XCTAssertEqual(RelayAuthError.invalidUrl.errorDescription(locale: ja), "リレー URL が正しくありません。")
        XCTAssertEqual(RelayAuthError.invalidUrl.errorDescription(locale: en), "The relay URL is not valid.")
        XCTAssertEqual(RelayAuthError.invalidUrl.errorDescription(locale: ko), "릴레이 URL이 올바르지 않습니다.")
        XCTAssertEqual(RelayAuthError.rateLimited(retryAfterSec: 30).errorDescription(locale: ja), "試行回数が多すぎます。30 秒後にやり直してください。")
        XCTAssertEqual(RelayAuthError.rateLimited(retryAfterSec: 30).errorDescription(locale: en), "Too many attempts. Try again in 30 s.")
        XCTAssertEqual(RelayAuthError.rateLimited(retryAfterSec: 30).errorDescription(locale: ko), "시도가 너무 많습니다. 30초 후에 다시 시도하세요.")
    }

    func testE2eeSessionRejectsSequenceOverflowAtUInt64Max() {
        let ch = String(repeating: "ab", count: 32)
        let kH2c = Data(repeating: 0x11, count: 32)
        let kC2h = Data(repeating: 0x22, count: 32)

        let txAtMax = E2eeSession.createClient(channelId: ch, kH2c: kH2c, kC2h: kC2h, txSeq: UInt64.max)
        XCTAssertThrowsError(try txAtMax.encryptData(Data("hi".utf8))) { error in
            XCTAssertEqual(error as? RemoteCryptoError, .sequenceOverflow)
        }

        let rx = E2eeSession.createHost(channelId: ch, kH2c: kH2c, kC2h: kC2h, nextRxSeq: 0)
        let maxEnv = EncryptedEnvelope(seq: UInt64.max, ct: Data(repeating: 0, count: 16).base64UrlEncodedString())
        XCTAssertThrowsError(try rx.decryptData(maxEnv)) { error in
            XCTAssertEqual(error as? RemoteCryptoError, .sequenceOverflow)
        }
    }
}
