import Foundation

enum KitL10n {
    private static let supportedLanguages: Set<String> = ["ja", "en", "ko"]

    static func resolvedLanguageCode(_ locale: Locale) -> String {
        if let code = locale.language.languageCode?.identifier.lowercased(),
           supportedLanguages.contains(code)
        {
            return code
        }
        let prefix = locale.identifier
            .split(whereSeparator: { $0 == "_" || $0 == "-" })
            .first
            .map { String($0).lowercased() } ?? ""
        if supportedLanguages.contains(prefix) {
            return prefix
        }
        return "ja"
    }

    static func resolvedLocale(_ locale: Locale) -> Locale {
        Locale(identifier: resolvedLanguageCode(locale))
    }

    private struct XCStringsCatalog: Decodable {
        struct Entry: Decodable {
            struct Localization: Decodable {
                struct StringUnit: Decodable {
                    let value: String
                }
                let stringUnit: StringUnit?
            }
            let localizations: [String: Localization]?
        }
        let strings: [String: Entry]
    }

    private static let xcstringsFallback: [String: [String: String]] = {
        guard let url = Bundle.module.url(forResource: "Localizable", withExtension: "xcstrings")
            ?? Bundle.module.url(forResource: "Localizable", withExtension: "xcstrings", subdirectory: "Resources"),
            let data = try? Data(contentsOf: url)
        else {
            return [:]
        }
        return decodeXCStrings(data)
    }()

    static func decodeXCStrings(_ data: Data) -> [String: [String: String]] {
        guard let catalog = try? JSONDecoder().decode(XCStringsCatalog.self, from: data) else {
            return [:]
        }
        var result: [String: [String: String]] = [:]
        for (key, entry) in catalog.strings {
            guard let localizations = entry.localizations else { continue }
            for (languageCode, localization) in localizations {
                guard let value = localization.stringUnit?.value else { continue }
                result[languageCode, default: [:]][key] = value
            }
        }
        return result
    }

    /// A row of a list asks for several strings each time it is drawn, and
    /// finding a bundle reads the disk.
    private static let bundles: [String: Bundle] = {
        var bundles: [String: Bundle] = [:]
        for code in supportedLanguages {
            guard let path = Bundle.module.path(forResource: code, ofType: "lproj") else { continue }
            bundles[code] = Bundle(path: path)
        }
        return bundles
    }()

    private static func localizedTemplate(forKey key: String, languageCode: String) -> String {
        if let lprojBundle = bundles[languageCode] {
            let value = lprojBundle.localizedString(forKey: key, value: "\u{0000}", table: "Localizable")
            if value != "\u{0000}" {
                return value
            }
        }
        if let value = xcstringsFallback[languageCode]?[key] {
            return value
        }
        return Bundle.module.localizedString(forKey: key, value: key, table: "Localizable")
    }

    static func string(_ key: String, locale: Locale = .current) -> String {
        localizedTemplate(forKey: key, languageCode: resolvedLanguageCode(locale))
    }

    static func format(_ key: String, locale: Locale = .current, _ arguments: CVarArg...) -> String {
        let resolved = resolvedLocale(locale)
        let template = localizedTemplate(forKey: key, languageCode: resolvedLanguageCode(resolved))
        return String(format: template, locale: resolved, arguments: arguments)
    }
}
