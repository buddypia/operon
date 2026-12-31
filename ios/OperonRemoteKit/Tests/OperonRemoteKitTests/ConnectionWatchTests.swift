import XCTest
@testable import OperonRemoteKit

final class ConnectionWatchTests: XCTestCase {
    private let start = Date(timeIntervalSince1970: 1_000_000)

    private func at(_ seconds: TimeInterval) -> Date {
        start.addingTimeInterval(seconds)
    }

    /// The relay may hold a Mac that is gone: the socket opens and no welcome
    /// ever comes.
    func testAConnectionWithNoWelcomeIsGivenUp() {
        var watch = ConnectionWatch(openedAt: start)
        XCTAssertEqual(watch.check(at: at(ConnectionWatch.welcomeWithin - 1)), .fine)
        XCTAssertEqual(watch.check(at: at(ConnectionWatch.welcomeWithin)), .lost)
    }

    func testAQuietMacIsAskedOnceAndThenGivenUp() {
        var watch = ConnectionWatch(openedAt: start)
        watch.heardFromMac(at: at(1))
        XCTAssertEqual(watch.check(at: at(25)), .fine)
        XCTAssertEqual(watch.check(at: at(26)), .ask)
        XCTAssertEqual(watch.check(at: at(27)), .fine)
        XCTAssertEqual(watch.check(at: at(36)), .lost)
    }

    func testAnAnswerKeepsTheConnection() {
        var watch = ConnectionWatch(openedAt: start)
        watch.heardFromMac(at: at(1))
        XCTAssertEqual(watch.check(at: at(26)), .ask)
        watch.heardFromMac(at: at(27))
        XCTAssertEqual(watch.check(at: at(51)), .fine)
        XCTAssertEqual(watch.check(at: at(52)), .ask)
    }

    /// Back from the background, the app asks at once and gives the Mac time to
    /// answer, whatever it was waiting for before.
    func testComingBackAsksBeforeGivingUp() {
        var watch = ConnectionWatch(openedAt: start)
        watch.heardFromMac(at: at(1))
        XCTAssertEqual(watch.check(at: at(26)), .ask)
        XCTAssertEqual(watch.ask(at: at(3_600)), .ask)
        XCTAssertEqual(watch.check(at: at(3_601)), .fine)
        XCTAssertEqual(watch.check(at: at(3_610)), .lost)
    }

    func testARefusalSaysWhy() {
        let ja = Locale(identifier: "ja")
        let en = Locale(identifier: "en")
        let ko = Locale(identifier: "ko")

        XCTAssertEqual(RelayRefusal.message(status: 503, locale: ja), "Mac がリレーに接続していません。")
        XCTAssertEqual(RelayRefusal.message(status: 503, locale: en), "Your Mac is not connected to the relay.")
        XCTAssertEqual(RelayRefusal.message(status: 503, locale: ko), "Mac이 릴레이에 연결되어 있지 않습니다.")

        XCTAssertEqual(RelayRefusal.message(status: 429, locale: ja), "リレーの利用上限に達しました。")
        XCTAssertEqual(RelayRefusal.message(status: 429, locale: en), "The relay rate limit has been reached.")
        XCTAssertEqual(RelayRefusal.message(status: 429, locale: ko), "릴레이 이용 한도에 도달했습니다.")

        XCTAssertEqual(RelayRefusal.message(status: 403, locale: ja), "リレーがこの端末を拒否しました。")
        XCTAssertEqual(RelayRefusal.message(status: 403, locale: en), "The relay rejected this device.")
        XCTAssertEqual(RelayRefusal.message(status: 403, locale: ko), "릴레이가 이 기기를 거부했습니다.")

        XCTAssertEqual(RelayRefusal.message(status: 401, locale: ja), "リレーへのサインインが必要です。")
        XCTAssertEqual(RelayRefusal.message(status: 401, locale: en), "Sign in to the relay is required.")
        XCTAssertEqual(RelayRefusal.message(status: 401, locale: ko), "릴레이 로그인이 필요합니다.")

        XCTAssertNil(RelayRefusal.message(status: 101, locale: en))
    }
}
