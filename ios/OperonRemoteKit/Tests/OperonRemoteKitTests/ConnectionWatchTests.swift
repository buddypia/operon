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
        XCTAssertEqual(RelayRefusal.message(status: 503), "Mac がリレーに接続していません。")
        XCTAssertNotNil(RelayRefusal.message(status: 429))
        XCTAssertNil(RelayRefusal.message(status: 101))
    }
}
