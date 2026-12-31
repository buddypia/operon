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

    private static func localizedTemplate(forKey key: String, languageCode: String) -> String {
        if let lprojPath = Bundle.module.path(forResource: languageCode, ofType: "lproj"),
           let lprojBundle = Bundle(path: lprojPath)
        {
            let value = lprojBundle.localizedString(forKey: key, value: "\u{0000}", table: "Localizable")
            if value != "\u{0000}" {
                return value
            }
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
