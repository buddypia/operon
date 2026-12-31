import Foundation

public enum EncodingError: Error, LocalizedError, Equatable {
    case invalidBase64Url
    case invalidHex

    public var errorDescription: String? {
        errorDescription(locale: .current)
    }

    public func errorDescription(locale: Locale = .current) -> String {
        switch self {
        case .invalidBase64Url, .invalidHex:
            return KitL10n.string("データの形式が正しくありません。", locale: locale)
        }
    }
}

public extension Data {
    /// Encode bytes as unpadded RFC 4648 base64url.
    func base64UrlEncodedString() -> String {
        base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }

    /// Decode an unpadded or padded base64url string cleanly.
    init(base64UrlEncoded string: String) throws {
        guard !string.isEmpty,
              string.range(of: "^[A-Za-z0-9_-]+={0,2}$", options: .regularExpression) != nil
        else {
            throw EncodingError.invalidBase64Url
        }
        var base64 = string
            .replacingOccurrences(of: "-", with: "+")
            .replacingOccurrences(of: "_", with: "/")
        let mod = base64.count % 4
        if mod == 1 {
            throw EncodingError.invalidBase64Url
        }
        if mod > 0 {
            base64 += String(repeating: "=", count: 4 - mod)
        }
        guard let decoded = Data(base64Encoded: base64) else {
            throw EncodingError.invalidBase64Url
        }
        self = decoded
    }

    /// Lowercase hexadecimal representation.
    func hexEncodedString() -> String {
        map { String(format: "%02x", $0) }.joined()
    }

    /// Decode an even-length hexadecimal string.
    init(hexEncoded string: String) throws {
        let chars = Array(string)
        guard chars.count % 2 == 0 else {
            throw EncodingError.invalidHex
        }
        var data = Data()
        data.reserveCapacity(chars.count / 2)
        for idx in stride(from: 0, to: chars.count, by: 2) {
            let pair = String(chars[idx...(idx + 1)])
            guard let byte = UInt8(pair, radix: 16) else {
                throw EncodingError.invalidHex
            }
            data.append(byte)
        }
        self = data
    }
}
