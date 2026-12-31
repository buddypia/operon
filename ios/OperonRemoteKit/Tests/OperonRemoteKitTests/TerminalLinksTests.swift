import XCTest
@testable import OperonRemoteKit

final class TerminalLinksTests: XCTestCase {
    func testDetectsUrlsAndFileSchemesWithTrailingPunctuation() {
        let text = "詳細: (https://example.com/docs/v1?a=1), ローカル file:///Users/alice/out/index.html:12."
        let links = TerminalLinks.detect(in: text)
        XCTAssertEqual(links.count, 2)
        XCTAssertEqual(links[0].kind, .url("https://example.com/docs/v1?a=1"))
        XCTAssertEqual(links[0].matchedText, "https://example.com/docs/v1?a=1")
        XCTAssertEqual(String(text[links[0].range]), "https://example.com/docs/v1?a=1")
        XCTAssertEqual(links[1].kind, .path(path: "/Users/alice/out/index.html", line: 12))
    }

    func testDetectsToolCallsRelativePathsAndBareFilenames() {
        let text = #"Read(src/remote/bridge.rs:42) と Edit("ios/Views/SessionView.swift:15:8") と demo.mp4 と README.md を確認"#
        let links = TerminalLinks.detect(in: text)
        XCTAssertEqual(links.map(\.kind), [
            .path(path: "src/remote/bridge.rs", line: 42),
            .path(path: "ios/Views/SessionView.swift", line: 15),
            .path(path: "demo.mp4", line: nil),
            .path(path: "README.md", line: nil),
        ])
        XCTAssertEqual(links[0].matchedText, "Read(src/remote/bridge.rs:42)")
        XCTAssertEqual(links[1].matchedText, #"Edit("ios/Views/SessionView.swift:15:8")"#)
        XCTAssertEqual(links[2].matchedText, "demo.mp4")
        XCTAssertEqual(links[3].matchedText, "README.md")
    }

    func testRejectsVersionNumbersAndDotSegments() {
        let text = "version v1.2.3 and 2.0.10 or .. or . and trailing. only"
        let links = TerminalLinks.detect(in: text)
        XCTAssertTrue(links.isEmpty, "Unexpected links: \(links)")
    }

    func testJapanesePrefixProducesAccurateNSRange() {
        let text = "出力ファイル: public/report.html:5 を生成しました"
        let links = TerminalLinks.detect(in: text)
        XCTAssertEqual(links.count, 1)
        let nsRange = NSRange(links[0].range, in: text)
        let extracted = (text as NSString).substring(with: nsRange)
        XCTAssertEqual(extracted, "public/report.html:5")
        XCTAssertEqual(links[0].kind, .path(path: "public/report.html", line: 5))
    }

    func testUniqueFileMentionsDeduplicatesAndPreservesOrder() {
        let text = "Read(a.swift:10) and a.swift:10 and b.png and https://example.com"
        let mentions = TerminalLinks.uniqueFileMentions(in: text)
        XCTAssertEqual(mentions, [
            DetectedFileMention(path: "a.swift", line: 10, fileKind: .code),
            DetectedFileMention(path: "b.png", line: nil, fileKind: .image),
        ])
    }

    func testFileKindClassificationMatchesHostCategories() {
        XCTAssertEqual(TerminalFileKind(path: "index.html"), .html)
        XCTAssertEqual(TerminalFileKind(path: "page.XHTML"), .html)
        XCTAssertEqual(TerminalFileKind(path: "clip.mp4"), .video)
        XCTAssertEqual(TerminalFileKind(path: "clip.mov"), .video)
        XCTAssertEqual(TerminalFileKind(path: "photo.png"), .image)
        XCTAssertEqual(TerminalFileKind(path: "vector.svg"), .image)
        XCTAssertEqual(TerminalFileKind(path: "voice.m4a"), .audio)
        XCTAssertEqual(TerminalFileKind(path: "spec.pdf"), .pdf)
        XCTAssertEqual(TerminalFileKind(path: "README.md"), .markdown)
        XCTAssertEqual(TerminalFileKind(path: "src/app.rs"), .code)
        XCTAssertEqual(TerminalFileKind(path: "web/app.ts"), .code)
        XCTAssertEqual(TerminalFileKind(path: "archive.zip"), .other)
        XCTAssertEqual(TerminalFileKind(path: ".gitignore"), .code)
        XCTAssertEqual(TerminalFileKind(path: ".dockerignore"), .code)
        XCTAssertEqual(TerminalFileKind(path: ".editorconfig"), .code)
        XCTAssertEqual(TerminalFileKind(path: ".clang-format"), .code)
        XCTAssertEqual(TerminalFileKind(path: "Makefile"), .code)
        XCTAssertEqual(TerminalFileKind(path: "LICENSE"), .code)
        XCTAssertEqual(TerminalFileKind(path: "CODEOWNERS"), .code)
        XCTAssertEqual(TerminalFileKind(path: ".mycustom"), .other)
        XCTAssertEqual(TerminalFileKind(path: "scripts/mytool"), .other)
        XCTAssertEqual(TerminalFileKind(path: "data.custom_ext"), .other)
        XCTAssertEqual(TerminalFileKind(wireKind: "video", path: "unknown"), .video)
    }

    func testDetectsDotfilesExtensionlessAndUnknownPathsAndRejectsFalsePositives() {
        let validText = "Modified .gitignore. See dir/.env:3, Makefile:10, Read(.dockerignore), scripts/mytool, .mycustom, foo.custom_ext, file.my-format, data.reallylongextension, bin/python3.12"
        let validKinds = TerminalLinks.detect(in: validText).map(\.kind)
        XCTAssertEqual(validKinds, [
            .path(path: ".gitignore", line: nil),
            .path(path: "dir/.env", line: 3),
            .path(path: "Makefile", line: 10),
            .path(path: ".dockerignore", line: nil),
            .path(path: "scripts/mytool", line: nil),
            .path(path: ".mycustom", line: nil),
            .path(path: "foo.custom_ext", line: nil),
            .path(path: "file.my-format", line: nil),
            .path(path: "data.reallylongextension", line: nil),
            .path(path: "bin/python3.12", line: nil),
        ])

        let rejectedText = ". .. ... .0 .unwrap() 2026/12/30 3/10 src/ license notice warning"
        XCTAssertTrue(TerminalLinks.detect(in: rejectedText).isEmpty, "Unexpected links in: \(rejectedText)")

        let nested = TerminalLinks.detect(in: "foo(Read(src/main.rs)) bar")
        XCTAssertEqual(nested.map(\.kind), [.path(path: "src/main.rs", line: nil)])
    }

    func testOperonFileURLRoundTripsPathsWithSpacesAndJapanese() {
        let path = "docs/設計 メモ/preview.html"
        let url = TerminalLinks.fileURL(path: path, line: 88)
        XCTAssertNotNil(url)
        XCTAssertEqual(url?.scheme, "operon-file")
        let parsed = url.flatMap(TerminalLinks.parseFileURL)
        XCTAssertEqual(parsed?.path, path)
        XCTAssertEqual(parsed?.line, 88)

        let noLineUrl = TerminalLinks.fileURL(path: "a.png")
        XCTAssertEqual(noLineUrl.flatMap(TerminalLinks.parseFileURL)?.path, "a.png")
        XCTAssertNil(noLineUrl.flatMap(TerminalLinks.parseFileURL)?.line)
    }

    func testRemoteFileCommandsAndEventsRoundTrip() throws {
        let readCmd = RemoteCommand.readRemoteFile(
            requestId: "r-read-1",
            sessionId: "ABC-123",
            path: "docs/index.html",
            offset: 24_576,
            maxBytes: 16_384
        )
        let readData = try JSONEncoder().encode(readCmd)
        let readJson = try JSONSerialization.jsonObject(with: readData) as? [String: Any]
        XCTAssertEqual(readJson?["type"] as? String, "read_remote_file")
        XCTAssertEqual(readJson?["request_id"] as? String, "r-read-1")
        XCTAssertEqual(readJson?["session_id"] as? String, "abc-123")
        XCTAssertEqual(readJson?["path"] as? String, "docs/index.html")
        XCTAssertEqual(readJson?["offset"] as? UInt64, 24_576)
        XCTAssertEqual(readJson?["max_bytes"] as? UInt32, 16_384)
        let decodedReadCmd = try JSONDecoder().decode(RemoteCommand.self, from: readData)
        XCTAssertEqual(
            decodedReadCmd,
            .readRemoteFile(
                requestId: "r-read-1",
                sessionId: "abc-123",
                path: "docs/index.html",
                offset: 24_576,
                maxBytes: 16_384
            )
        )

        let listCmd = RemoteCommand.listSessionFiles(
            requestId: "r-list-1",
            sessionId: "DEF-456",
            query: "swift"
        )
        let listData = try JSONEncoder().encode(listCmd)
        let listJson = try JSONSerialization.jsonObject(with: listData) as? [String: Any]
        XCTAssertEqual(listJson?["type"] as? String, "list_session_files")
        XCTAssertEqual(listJson?["query"] as? String, "swift")
        XCTAssertEqual(
            try JSONDecoder().decode(RemoteCommand.self, from: listData),
            .listSessionFiles(requestId: "r-list-1", sessionId: "def-456", query: "swift")
        )

        let chunkJson = """
        {
          "type": "remote_file_chunk",
          "request_id": "r-read-1",
          "session_id": "abc-123",
          "path": "docs/index.html",
          "name": "index.html",
          "file_kind": "html",
          "mime_type": "text/html; charset=utf-8",
          "total_bytes": 120,
          "offset": 0,
          "next_offset": 64,
          "is_text": true,
          "text": "<h1>Hello</h1>"
        }
        """
        let chunkEvent = try JSONDecoder().decode(RemoteEvent.self, from: Data(chunkJson.utf8))
        guard case .remoteFileChunk(let chunk) = chunkEvent else {
            return XCTFail("Expected remoteFileChunk")
        }
        XCTAssertEqual(chunk.requestId, "r-read-1")
        XCTAssertEqual(chunk.fileKind, "html")
        XCTAssertEqual(chunk.nextOffset, 64)
        XCTAssertTrue(chunk.isText)
        XCTAssertEqual(chunk.text, "<h1>Hello</h1>")
        XCTAssertFalse(chunk.truncated)
        let reencodedChunk = try JSONDecoder().decode(RemoteEvent.self, from: try JSONEncoder().encode(chunkEvent))
        XCTAssertEqual(reencodedChunk, chunkEvent)

        let filesJson = """
        {
          "type": "session_files",
          "request_id": "r-list-1",
          "session_id": "def-456",
          "files": [
            {"path": "README.md", "file_kind": "markdown", "size_bytes": 512},
            {"path": "demo.mp4", "file_kind": "video"}
          ],
          "truncated": true
        }
        """
        let filesEvent = try JSONDecoder().decode(RemoteEvent.self, from: Data(filesJson.utf8))
        guard case .sessionFiles(let filesPayload) = filesEvent else {
            return XCTFail("Expected sessionFiles")
        }
        XCTAssertEqual(filesPayload.files.count, 2)
        XCTAssertEqual(filesPayload.files[0], RemoteFileEntry(path: "README.md", fileKind: "markdown", sizeBytes: 512))
        XCTAssertEqual(filesPayload.files[1], RemoteFileEntry(path: "demo.mp4", fileKind: "video", sizeBytes: nil))
        XCTAssertTrue(filesPayload.truncated)
        let reencodedFiles = try JSONDecoder().decode(RemoteEvent.self, from: try JSONEncoder().encode(filesEvent))
        XCTAssertEqual(reencodedFiles, filesEvent)
    }

    func testFileKindAndPermissionModeLocalization() {
        let ja = Locale(identifier: "ja")
        let en = Locale(identifier: "en")
        let ko = Locale(identifier: "ko")

        XCTAssertEqual(TerminalFileKind.video.displayBadge(locale: ja), "動画")
        XCTAssertEqual(TerminalFileKind.video.displayBadge(locale: en), "Video")
        XCTAssertEqual(TerminalFileKind.video.displayBadge(locale: ko), "동영상")
        XCTAssertEqual(TerminalFileKind.image.displayBadge(locale: en), "Image")
        XCTAssertEqual(TerminalFileKind.audio.displayBadge(locale: ko), "오디오")
        XCTAssertEqual(TerminalFileKind.code.displayBadge(locale: en), "Code")
        XCTAssertEqual(TerminalFileKind.other.displayBadge(locale: en), "File")
        XCTAssertEqual(TerminalFileKind.other.displayBadge(locale: ko), "파일")

        XCTAssertEqual(RemotePermissionMode.readOnly.displayLabel(locale: ja), "読み取り専用")
        XCTAssertEqual(RemotePermissionMode.readOnly.displayLabel(locale: en), "Read-only")
        XCTAssertEqual(RemotePermissionMode.readOnly.displayLabel(locale: ko), "읽기 전용")
        XCTAssertEqual(RemotePermissionMode.chatAndApprove.displayLabel(locale: ja), "対話と承認")
        XCTAssertEqual(RemotePermissionMode.chatAndApprove.displayLabel(locale: en), "Chat & approve")
        XCTAssertEqual(RemotePermissionMode.chatAndApprove.displayLabel(locale: ko), "대화 및 승인")
        XCTAssertEqual(RemotePermissionMode.fullControl.displayLabel(locale: ja), "フル操作")
        XCTAssertEqual(RemotePermissionMode.fullControl.displayLabel(locale: en), "Full control")
        XCTAssertEqual(RemotePermissionMode.fullControl.displayLabel(locale: ko), "전체 제어")
    }
}
