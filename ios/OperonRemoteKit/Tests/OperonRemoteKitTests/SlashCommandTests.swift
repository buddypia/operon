import XCTest
@testable import OperonRemoteKit

final class SlashCommandTests: XCTestCase {
    func testEachAgentCliOffersItsOwnCommands() {
        let claude = SlashCommandCatalog.commands(for: "claude").map(\.command)
        XCTAssertEqual(Array(claude.prefix(3)), ["/resume", "/rewind", "/clear"])
        XCTAssertTrue(SlashCommandCatalog.commands(for: "codex").map(\.command).contains("/new"))
        XCTAssertTrue(SlashCommandCatalog.commands(for: "gemini").map(\.command).contains("/compress"))
        XCTAssertTrue(SlashCommandCatalog.commands(for: "opencode").map(\.command).contains("/undo"))
        XCTAssertTrue(SlashCommandCatalog.commands(for: "terminal").isEmpty)
        XCTAssertTrue(SlashCommandCatalog.commands(for: "unknown").isEmpty)
    }

    func testCommandsAreUniqueSlashWordsAndDiscardingOnesAsk() {
        for agent in ["claude", "codex", "gemini", "opencode"] {
            let commands = SlashCommandCatalog.commands(for: agent)
            XCTAssertEqual(Set(commands.map(\.id)).count, commands.count, agent)
            for command in commands {
                XCTAssertTrue(command.command.hasPrefix("/"), command.command)
                XCTAssertFalse(command.command.contains(" "), command.command)
                XCTAssertFalse(command.label.isEmpty, command.command)
            }
            let discarding = commands.filter { ["/clear", "/new"].contains($0.command) }
            XCTAssertFalse(discarding.isEmpty, agent)
            XCTAssertTrue(discarding.allSatisfy(\.confirms), agent)
        }
    }
}
