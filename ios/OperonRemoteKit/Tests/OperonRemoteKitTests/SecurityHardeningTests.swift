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
        let client = RelayAuthClient(session: session)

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
            guard case .invalidPassword = error else {
                XCTFail("Unexpected RelayAuthError: \(error)")
                return
            }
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
    }
}
