import XCTest
@testable import OperonRemoteKit

final class SlashCommandTests: XCTestCase {
    func testEachAgentCliOffersItsOwnCommands() {
        let claude = SlashCommandCatalog.commands(for: "claude").map(\.command)
        XCTAssertEqual(Array(claude.prefix(3)), ["/resume", "/rewind", "/clear"])
        XCTAssertTrue(claude.contains("/plan"))
        XCTAssertTrue(claude.contains("/review"))
        XCTAssertTrue(claude.contains("/tasks"))
        XCTAssertTrue(claude.contains("/memory"))

        let codex = SlashCommandCatalog.commands(for: "codex").map(\.command)
        XCTAssertTrue(codex.contains("/new"))
        XCTAssertTrue(codex.contains("/plan"))
        XCTAssertTrue(codex.contains("/mention"))
        XCTAssertTrue(codex.contains("/debug-config"))

        let agy = SlashCommandCatalog.commands(for: "gemini").map(\.command)
        XCTAssertTrue(agy.contains("/swarm"))
        XCTAssertTrue(agy.contains("/goal"))
        XCTAssertTrue(agy.contains("/teamwork"))
        XCTAssertTrue(agy.contains("/plan"))
        XCTAssertTrue(agy.contains("/grill-me"))
        XCTAssertTrue(agy.contains("/boost"))
        XCTAssertTrue(agy.contains("/compact"))
        XCTAssertTrue(agy.contains("/model"))
        XCTAssertTrue(agy.contains("/usage"))
        XCTAssertTrue(agy.contains("/resume"))
        XCTAssertTrue(agy.contains("/clear"))
        XCTAssertFalse(agy.contains("/compress"))
        XCTAssertEqual(SlashCommandCatalog.commands(for: "agy"), SlashCommandCatalog.commands(for: "gemini"))

        let opencode = SlashCommandCatalog.commands(for: "opencode").map(\.command)
        XCTAssertTrue(opencode.contains("/undo"))
        XCTAssertTrue(opencode.contains("/redo"))
        XCTAssertTrue(opencode.contains("/agent"))
        XCTAssertTrue(opencode.contains("/share"))

        let grok = SlashCommandCatalog.commands(for: "grok").map(\.command)
        XCTAssertTrue(grok.contains("/plan"))
        XCTAssertTrue(grok.contains("/review"))
        XCTAssertTrue(grok.contains("/diff"))
        XCTAssertTrue(grok.contains("/clear"))

        XCTAssertTrue(SlashCommandCatalog.commands(for: "terminal").isEmpty)
        XCTAssertTrue(SlashCommandCatalog.commands(for: "unknown").isEmpty)
    }

    func testCommandsAreUniqueSlashWordsAndDiscardingOnesAsk() {
        for agent in ["claude", "codex", "gemini", "opencode", "grok"] {
            let commands = SlashCommandCatalog.commands(for: agent)
            XCTAssertEqual(Set(commands.map(\.id)).count, commands.count, agent)
            XCTAssertFalse(SlashCommandCatalog.quickCommands(for: agent).isEmpty, agent)
            for command in commands {
                XCTAssertTrue(command.command.hasPrefix("/"), command.command)
                XCTAssertFalse(command.command.contains(" "), command.command)
                XCTAssertFalse(command.label.isEmpty, command.command)
                XCTAssertFalse(command.detail.isEmpty, command.command)
            }
            let discarding = commands.filter { ["/clear", "/new"].contains($0.command) }
            XCTAssertFalse(discarding.isEmpty, agent)
            XCTAssertTrue(discarding.allSatisfy(\.confirms), agent)
        }
    }

    func testSearchGroupingAndComposeText() {
        // Command name with and without leading slash
        XCTAssertEqual(SlashCommandCatalog.search("/swarm", for: "gemini").map(\.command), ["/swarm"])
        XCTAssertEqual(SlashCommandCatalog.search("swarm", for: "gemini").map(\.command), ["/swarm"])
        // Japanese label and description
        XCTAssertTrue(SlashCommandCatalog.search("圧縮", for: "gemini").map(\.command).contains("/compact"))
        XCTAssertTrue(SlashCommandCatalog.search("自律", for: "gemini").map(\.command).contains("/goal"))
        // Multilingual keywords and multi-word query
        XCTAssertTrue(SlashCommandCatalog.search("multi parallel", for: "gemini").map(\.command).contains("/swarm"))
        XCTAssertTrue(SlashCommandCatalog.search("병렬", for: "gemini").map(\.command).contains("/swarm"))
        XCTAssertEqual(SlashCommandCatalog.search("", for: "gemini").count, SlashCommandCatalog.commands(for: "gemini").count)

        let groups = SlashCommandCatalog.grouped(SlashCommandCatalog.commands(for: "gemini"))
        XCTAssertEqual(groups.map(\.category), [.cliSpecific, .session, .tools])

        let swarm = SlashCommandCatalog.commands(for: "gemini").first { $0.command == "/swarm" }!
        XCTAssertTrue(swarm.takesArgument)
        XCTAssertEqual(SlashCommandCatalog.composeText(for: swarm, existing: ""), "/swarm ")
        XCTAssertEqual(SlashCommandCatalog.composeText(for: swarm, existing: "fix bug"), "/swarm fix bug")
        XCTAssertEqual(SlashCommandCatalog.composeText(for: swarm, existing: "/swarm already"), "/swarm already")
        XCTAssertEqual(SlashCommandCatalog.composeText(for: swarm, existing: "/swarm"), "/swarm")
    }
}
