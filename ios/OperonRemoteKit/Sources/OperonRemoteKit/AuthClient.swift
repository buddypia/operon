import Foundation

public struct AuthStatusResponse: Codable, Equatable, Sendable {
    public let authRequired: Bool
    public let authenticated: Bool
    public let locked: Bool?
    public let misconfigured: Bool?
}

public struct AuthLoginResponse: Codable, Equatable, Sendable {
    public let ok: Bool?
    public let expiresAt: UInt64?
    public let sessionToken: String?
    public let error: String?
    public let retryAfterSec: Int?
}

public enum RelayAuthError: Error, LocalizedError, Equatable {
    case invalidUrl
    case serverError(String)
    case invalidPassword(String)
    case rateLimited(retryAfterSec: Int)

    public var errorDescription: String? {
        errorDescription(locale: .current)
    }

    public func errorDescription(locale: Locale = .current) -> String {
        switch self {
        case .invalidUrl:
            return KitL10n.string("リレー URL が正しくありません。", locale: locale)
        case .serverError(let msg):
            return msg
        case .invalidPassword(let msg):
            return msg
        case .rateLimited(let sec):
            return KitL10n.format("試行回数が多すぎます。%lld 秒後にやり直してください。", locale: locale, Int64(sec))
        }
    }
}

public final class RelayNoRedirectDelegate: NSObject, URLSessionTaskDelegate, Sendable {
    public override init() {
        super.init()
    }

    public func urlSession(
        _ session: URLSession,
        task: URLSessionTask,
        willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest,
        completionHandler: @escaping (URLRequest?) -> Void
    ) {
        // Never follow redirects on requests that carry Authorization or owner credentials.
        completionHandler(nil)
    }
}

public final class RelayAuthClient: Sendable {
    public static let maxPasswordLength = 1024
    private let session: URLSession
    private let locale: Locale

    public static func makeHardenedSession(
        timeoutIntervalForRequest: TimeInterval = 15,
        timeoutIntervalForResource: TimeInterval = 30
    ) -> URLSession {
        let config = URLSessionConfiguration.ephemeral
        config.urlCache = nil
        config.requestCachePolicy = .reloadIgnoringLocalCacheData
        config.httpCookieStorage = nil
        config.httpShouldSetCookies = false
        config.urlCredentialStorage = nil
        config.waitsForConnectivity = false
        config.timeoutIntervalForRequest = timeoutIntervalForRequest
        config.timeoutIntervalForResource = timeoutIntervalForResource
        return URLSession(configuration: config, delegate: RelayNoRedirectDelegate(), delegateQueue: nil)
    }

    public init(session: URLSession? = nil, locale: Locale = .current) {
        self.session = session ?? Self.makeHardenedSession()
        self.locale = locale
    }

    public func fetchStatus(
        relayOrigin: String,
        bearerToken: String?,
        locale: Locale? = nil
    ) async throws -> AuthStatusResponse {
        let activeLocale = locale ?? self.locale
        let normalizedOrigin: String
        do {
            normalizedOrigin = try RemoteCrypto.validateRelayOrigin(relayOrigin, locale: activeLocale)
        } catch {
            throw RelayAuthError.invalidUrl
        }
        guard let url = URL(string: "\(normalizedOrigin)/api/auth/status") else {
            throw RelayAuthError.invalidUrl
        }
        var request = URLRequest(url: url)
        request.httpMethod = "GET"
        request.cachePolicy = .reloadIgnoringLocalCacheData
        if let token = bearerToken, !token.isEmpty {
            request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        }
        let (data, response) = try await session.data(for: request)
        guard let http = response as? HTTPURLResponse else {
            throw RelayAuthError.serverError(
                KitL10n.string("リレーの応答を読み取れませんでした。", locale: activeLocale)
            )
        }
        if (300...399).contains(http.statusCode) {
            throw RelayAuthError.serverError(
                KitL10n.string("リレーが別の URL へ転送しようとしたため、中止しました。", locale: activeLocale)
            )
        }
        guard (200...299).contains(http.statusCode) else {
            throw RelayAuthError.serverError(
                KitL10n.format("リレーがエラーを返しました（HTTP %lld）。", locale: activeLocale, Int64(http.statusCode))
            )
        }
        return try JSONDecoder().decode(AuthStatusResponse.self, from: data)
    }

    public func login(
        relayOrigin: String,
        password: String,
        locale: Locale? = nil
    ) async throws -> AuthLoginResponse {
        let activeLocale = locale ?? self.locale
        let normalizedOrigin: String
        do {
            normalizedOrigin = try RemoteCrypto.validateRelayOrigin(relayOrigin, locale: activeLocale)
        } catch {
            throw RelayAuthError.invalidUrl
        }
        guard !password.isEmpty, password.count <= Self.maxPasswordLength else {
            throw RelayAuthError.invalidPassword(
                KitL10n.string("パスワードの長さが正しくありません。", locale: activeLocale)
            )
        }
        guard let url = URL(string: "\(normalizedOrigin)/api/auth/login") else {
            throw RelayAuthError.invalidUrl
        }
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        request.cachePolicy = .reloadIgnoringLocalCacheData
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.setValue("native", forHTTPHeaderField: "X-Operon-Client")
        request.httpBody = try JSONEncoder().encode(["password": password])

        let (data, response) = try await session.data(for: request)
        guard let http = response as? HTTPURLResponse else {
            throw RelayAuthError.serverError(
                KitL10n.string("リレーの応答を読み取れませんでした。", locale: activeLocale)
            )
        }
        if (300...399).contains(http.statusCode) {
            throw RelayAuthError.serverError(
                KitL10n.string("リレーが別の URL へ転送しようとしたため、中止しました。", locale: activeLocale)
            )
        }

        let decoded = try? JSONDecoder().decode(AuthLoginResponse.self, from: data)
        if http.statusCode == 429 {
            let retry = decoded?.retryAfterSec
                ?? Int(http.value(forHTTPHeaderField: "Retry-After") ?? "60")
                ?? 60
            throw RelayAuthError.rateLimited(retryAfterSec: retry)
        }
        if http.statusCode == 401 || http.statusCode == 403 {
            throw RelayAuthError.invalidPassword(
                KitL10n.string("パスワードが正しくありません。", locale: activeLocale)
            )
        }
        guard (200...299).contains(http.statusCode) else {
            throw RelayAuthError.serverError(
                KitL10n.format("リレーがエラーを返しました（HTTP %lld）。", locale: activeLocale, Int64(http.statusCode))
            )
        }
        return decoded ?? AuthLoginResponse(ok: true, expiresAt: nil, sessionToken: nil, error: nil, retryAfterSec: nil)
    }

    public func logout(relayOrigin: String, bearerToken: String?) async {
        guard let normalizedOrigin = try? RemoteCrypto.validateRelayOrigin(relayOrigin),
              let url = URL(string: "\(normalizedOrigin)/api/auth/logout")
        else {
            return
        }
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        request.cachePolicy = .reloadIgnoringLocalCacheData
        if let token = bearerToken, !token.isEmpty {
            request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        }
        _ = try? await session.data(for: request)
    }
}
