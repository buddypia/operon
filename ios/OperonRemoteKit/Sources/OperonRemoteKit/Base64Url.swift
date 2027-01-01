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
        let size = count / 3 * 4 + [0, 2, 3][count % 3]
        guard size > 0 else { return "" }
        return withUnsafeBytes { (input: UnsafeRawBufferPointer) -> String in
            String(unsafeUninitializedCapacity: size) { output in
                var out = 0
                var at = 0
                while at < input.count {
                    let left = input.count - at
                    let word = UInt32(input[at]) << 16
                        | (left > 1 ? UInt32(input[at + 1]) << 8 : 0)
                        | (left > 2 ? UInt32(input[at + 2]) : 0)
                    for digit in 0...Swift.min(left, 3) {
                        output[out] = Base64Url.letter(UInt8(truncatingIfNeeded: word >> (18 - 6 * digit)) & 0x3F)
                        out += 1
                    }
                    at += 3
                }
                return out
            }
        }
    }

    /// Decode an unpadded or padded base64url string cleanly.
    init(base64UrlEncoded string: String) throws {
        var string = string
        self = try string.withUTF8 { try Data(base64UrlEncoded: $0) }
    }

    /// The same for the bytes of such a string. Every frame from the Mac comes
    /// through here, so it makes one pass and no copies.
    init(base64UrlEncoded text: UnsafeBufferPointer<UInt8>) throws {
        var size = text.count
        while size > 0, text.count - size < 2, text[size - 1] == UInt8(ascii: "=") { size -= 1 }
        let rest = size % 4
        guard size > 0, rest != 1, text.count - size <= (4 - rest) % 4 else {
            throw EncodingError.invalidBase64Url
        }
        var decoded = Data(count: size / 4 * 3 + Swift.max(rest - 1, 0))
        // Older compilers cannot tell Foundation's two versions of this apart without the types.
        let valid = decoded.withUnsafeMutableBytes { (output: UnsafeMutableRawBufferPointer) -> Bool in
            Base64Url.values.withUnsafeBufferPointer { values -> Bool in
                var out = 0
                var at = 0
                // 0xFF marks a byte outside the alphabet; no value has its top bits.
                var seen: UInt8 = 0
                while at + 4 <= size {
                    let a = values[Int(text[at])], b = values[Int(text[at + 1])]
                    let c = values[Int(text[at + 2])], d = values[Int(text[at + 3])]
                    seen |= a | b | c | d
                    output[out] = a << 2 | b >> 4
                    output[out + 1] = b << 4 | c >> 2
                    output[out + 2] = c << 6 | d
                    at += 4
                    out += 3
                }
                if rest > 0 {
                    let a = values[Int(text[at])], b = values[Int(text[at + 1])]
                    let c = rest == 3 ? values[Int(text[at + 2])] : 0
                    seen |= a | b | c
                    output[out] = a << 2 | b >> 4
                    if rest == 3 { output[out + 1] = b << 4 | c >> 2 }
                }
                return seen < 0x40
            }
        }
        guard valid else { throw EncodingError.invalidBase64Url }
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

private enum Base64Url {
    /// The value of each byte, or 0xFF for one outside the alphabet.
    static let values: [UInt8] = {
        var values = [UInt8](repeating: 0xFF, count: 256)
        for value in UInt8(0)..<64 { values[Int(letter(value))] = value }
        return values
    }()

    static func letter(_ value: UInt8) -> UInt8 {
        switch value {
        case 0..<26: return UInt8(ascii: "A") + value
        case 26..<52: return UInt8(ascii: "a") + value - 26
        case 52..<62: return UInt8(ascii: "0") + value - 52
        case 62: return UInt8(ascii: "-")
        default: return UInt8(ascii: "_")
        }
    }
}
