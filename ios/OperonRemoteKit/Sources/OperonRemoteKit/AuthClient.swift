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
        switch self {
        case .invalidUrl:
            return "Invalid relay URL"
        case .serverError(let msg):
            return msg
        case .invalidPassword(let msg):
            return msg
        case .rateLimited(let sec):
            return "試行回数が多すぎます。\(sec)秒後に再試行してください。"
        }
    }
}

public final class RelayAuthClient: Sendable {
    private let session: URLSession

    public init(session: URLSession = .shared) {
        self.session = session
    }

    public func fetchStatus(relayOrigin: String, bearerToken: String?) async throws -> AuthStatusResponse {
        guard let url = URL(string: "\(relayOrigin)/api/auth/status") else {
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
            throw RelayAuthError.serverError("Invalid HTTP response")
        }
        guard (200...299).contains(http.statusCode) else {
            throw RelayAuthError.serverError("HTTP \(http.statusCode)")
        }
        return try JSONDecoder().decode(AuthStatusResponse.self, from: data)
    }

    public func login(relayOrigin: String, password: String) async throws -> AuthLoginResponse {
        guard let url = URL(string: "\(relayOrigin)/api/auth/login") else {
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
            throw RelayAuthError.serverError("Invalid HTTP response")
        }

        let decoded = try? JSONDecoder().decode(AuthLoginResponse.self, from: data)
        if http.statusCode == 429 {
            let retry = decoded?.retryAfterSec
                ?? Int(http.value(forHTTPHeaderField: "Retry-After") ?? "60")
                ?? 60
            throw RelayAuthError.rateLimited(retryAfterSec: retry)
        }
        if http.statusCode == 401 || http.statusCode == 403 {
            throw RelayAuthError.invalidPassword(decoded?.error ?? "パスワードが正しくありません")
        }
        guard (200...299).contains(http.statusCode) else {
            throw RelayAuthError.serverError(decoded?.error ?? "HTTP \(http.statusCode)")
        }
        return decoded ?? AuthLoginResponse(ok: true, expiresAt: nil, sessionToken: nil, error: nil, retryAfterSec: nil)
    }

    public func logout(relayOrigin: String, bearerToken: String?) async {
        guard let url = URL(string: "\(relayOrigin)/api/auth/logout") else {
            return
        }
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        if let token = bearerToken, !token.isEmpty {
            request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        }
        _ = try? await session.data(for: request)
    }
}
