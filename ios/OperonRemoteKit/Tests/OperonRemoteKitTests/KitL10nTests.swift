import XCTest
@testable import OperonRemoteKit

final class KitL10nTests: XCTestCase {
    func testDecodeXCStringsParsesLocalizationsAndIgnoresMalformedEntries() {
        let json = """
        {
          "sourceLanguage": "ja",
          "strings": {
            "5 時間枠": {
              "localizations": {
                "ja": { "stringUnit": { "state": "translated", "value": "5 時間枠" } },
                "en": { "stringUnit": { "state": "translated", "value": "5-hour window" } },
                "ko": { "stringUnit": { "state": "translated", "value": "5시간 한도" } }
              }
            },
            "missing_unit": {
              "localizations": {
                "en": { "comment": "no stringUnit" }
              }
            },
            "empty_entry": {}
          }
        }
        """
        let decoded = KitL10n.decodeXCStrings(Data(json.utf8))
        XCTAssertEqual(decoded["ja"]?["5 時間枠"], "5 時間枠")
        XCTAssertEqual(decoded["en"]?["5 時間枠"], "5-hour window")
        XCTAssertEqual(decoded["ko"]?["5 時間枠"], "5시간 한도")
        XCTAssertNil(decoded["en"]?["missing_unit"])
        XCTAssertNil(decoded["ja"]?["empty_entry"])

        XCTAssertEqual(KitL10n.decodeXCStrings(Data("{not valid json".utf8)), [:])
    }

    func testStringAndFormatResolveJapaneseEnglishKoreanAndFallback() {
        XCTAssertEqual(KitL10n.string("5 時間枠", locale: Locale(identifier: "ja")), "5 時間枠")
        XCTAssertEqual(KitL10n.string("5 時間枠", locale: Locale(identifier: "en_US")), "5-hour window")
        XCTAssertEqual(KitL10n.string("5 時間枠", locale: Locale(identifier: "ko_KR")), "5시간 한도")
        XCTAssertEqual(KitL10n.string("5 時間枠", locale: Locale(identifier: "fr_FR")), "5 時間枠")

        XCTAssertEqual(KitL10n.format("%lld 分", locale: Locale(identifier: "ja"), 3), "3 分")
        XCTAssertEqual(KitL10n.format("%lld 分", locale: Locale(identifier: "en"), 3), "3 min")
        XCTAssertEqual(KitL10n.format("%lld 分", locale: Locale(identifier: "ko"), 3), "3분")
        XCTAssertEqual(KitL10n.format("%lld 分", locale: Locale(identifier: "fr"), 3), "3 分")
    }
}
