import Foundation

/// Mirrors Rust's `TerminalFileKind` / `classify_remote_file` so desktop,
/// Mac bridge, and iOS agree on file-type menus and previews.
public enum TerminalFileKind: String, Codable, Equatable, Hashable, Sendable {
    case html
    case video
    case image
    case audio
    case pdf
    case markdown
    case code
    case other

    public init(path: String) {
        let lower = path.lowercased()
        let fileName = (lower.split(separator: "/").last.map(String.init) ?? lower)
        let ext: String
        if let dot = fileName.lastIndex(of: ".") {
            ext = String(fileName[fileName.index(after: dot)...])
        } else {
            ext = ""
        }

        if Self.isWellKnownTextFilename(fileName) {
            self = .code
            return
        }

        switch ext {
        case "html", "htm", "xhtml", "mhtml":
            self = .html
        case "md", "markdown", "mdx":
            self = .markdown
        case "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tiff", "tif", "heic", "svg":
            self = .image
        case "mp4", "mov", "m4v", "webm", "mkv", "avi", "flv", "wmv":
            self = .video
        case "mp3", "wav", "m4a", "aac", "flac", "ogg", "opus", "aiff":
            self = .audio
        case "pdf":
            self = .pdf
        case "rs", "js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts",
             "py", "go", "rb", "sh", "bash", "zsh", "c", "h", "cc", "cp",
             "cpp", "cxx", "hpp", "hxx", "swift", "kt", "kts", "java", "cs",
             "m", "mm", "php", "vue", "sql", "xml", "xsd", "xsl", "xslt",
             "css", "json", "toml", "yaml", "yml", "ini", "cfg", "conf",
             "properties", "lua", "txt", "log", "csv", "tsv", "env",
             "gitignore", "lock", "diff", "patch", "graphql", "proto",
             "prisma", "rtf", "ignore", "gql", "scss", "sass", "less",
             "svelte", "astro", "tf", "tfvars", "hcl", "nix", "zig", "ex",
             "exs", "erl", "hrl", "hs", "ml", "mli", "clj", "cljs", "edn",
             "scala", "groovy", "gradle", "dart", "r", "jl", "pl", "pm",
             "fish", "ps1", "bat", "cmd", "cmake", "mk", "tex", "rst",
             "adoc", "org", "jsonc", "json5", "jsonl", "ndjson", "plist",
             "entitlements", "xcconfig", "podspec", "mod", "sum", "work",
             "csproj", "sln", "fs", "vb", "wgsl", "glsl", "hlsl", "metal",
             "sol", "editorconfig", "gitattributes", "dockerignore", "npmrc":
            self = .code
        default:
            self = .other
        }
    }

    private static let wellKnownTextFilenames: Set<String> = [
        ".env", ".envrc", ".editorconfig", ".gitattributes", ".gitmodules",
        ".gitconfig", ".gitkeep", ".keep", ".mailmap", ".npmrc", ".yarnrc",
        ".nvmrc", ".eslintrc", ".prettierrc", ".babelrc", ".stylelintrc",
        ".commitlintrc", ".lintstagedrc", ".browserslistrc", ".htaccess",
        ".htpasswd", ".bashrc", ".bash_profile", ".bash_logout", ".zshrc",
        ".zshenv", ".zprofile", ".profile", ".vimrc", ".gvimrc", ".inputrc",
        ".screenrc", ".wgetrc", ".curlrc", ".netrc", ".pypirc", ".gemrc",
        ".irbrc", ".pryrc", ".clang-format", ".clang-tidy", ".flake8",
        ".pylintrc", ".tool-versions", ".node-version", ".python-version",
        ".ruby-version", ".rust-version", ".java-version", ".swift-version",
        ".go-version", ".terraform-version", ".direnvrc", ".watchmanconfig",
        ".flowconfig", ".luacheckrc", ".markdownlintrc", "makefile",
        "gnumakefile", "dockerfile", "containerfile", "justfile", "rakefile",
        "gemfile", "podfile", "fastfile", "brewfile", "procfile",
        "vagrantfile", "jenkinsfile", "caddyfile", "taskfile", "tiltfile",
        "earthfile", "license", "licence", "copying", "notice", "authors",
        "contributors", "readme", "changelog", "changes", "history", "news",
        "install", "todo", "codeowners", "owners", "security", "version",
        "gradlew", "mvnw", "configure",
    ]

    private static func isWellKnownTextFilename(_ nameLower: String) -> Bool {
        if nameLower.hasPrefix(".") && nameLower.hasSuffix("ignore") {
            return true
        }
        if nameLower.hasPrefix(".env.")
            || nameLower.hasPrefix(".eslintrc.")
            || nameLower.hasPrefix(".prettierrc.")
            || nameLower.hasPrefix(".babelrc.")
            || nameLower.hasPrefix("dockerfile.")
            || nameLower.hasPrefix("containerfile.")
        {
            return true
        }
        return wellKnownTextFilenames.contains(nameLower)
    }

    public init(wireKind: String, path: String? = nil) {
        if let exact = TerminalFileKind(rawValue: wireKind.lowercased()) {
            self = exact
        } else if let path {
            self = TerminalFileKind(path: path)
        } else {
            self = .other
        }
    }

    public var displayBadge: String {
        displayBadge(locale: .current)
    }

    public func displayBadge(locale: Locale = .current) -> String {
        switch self {
        case .html: return "HTML"
        case .video: return KitL10n.string("動画", locale: locale)
        case .image: return KitL10n.string("画像", locale: locale)
        case .audio: return KitL10n.string("音声", locale: locale)
        case .pdf: return "PDF"
        case .markdown: return "Markdown"
        case .code: return KitL10n.string("コード", locale: locale)
        case .other: return KitL10n.string("ファイル", locale: locale)
        }
    }

    public var systemImage: String {
        switch self {
        case .html: return "globe"
        case .video: return "film"
        case .image: return "photo"
        case .audio: return "waveform"
        case .pdf: return "doc.richtext"
        case .markdown: return "doc.text"
        case .code: return "chevron.left.forwardslash.chevron.right"
        case .other: return "doc"
        }
    }
}

public enum TerminalTargetKind: Equatable, Hashable, Sendable {
    case path(path: String, line: Int?)
    case url(String)
}

public struct DetectedTerminalLink: Equatable, Hashable, Sendable {
    public let range: Range<String.Index>
    public let matchedText: String
    public let kind: TerminalTargetKind

    public init(range: Range<String.Index>, matchedText: String, kind: TerminalTargetKind) {
        self.range = range
        self.matchedText = matchedText
        self.kind = kind
    }

    public var fileKind: TerminalFileKind? {
        switch kind {
        case .path(let path, _):
            return TerminalFileKind(path: path)
        case .url:
            return nil
        }
    }

    public var linkURL: URL? {
        switch kind {
        case .path(let path, let line):
            return TerminalLinks.fileURL(path: path, line: line)
        case .url(let raw):
            guard let url = URL(string: raw),
                  let scheme = url.scheme?.lowercased(),
                  scheme == "http" || scheme == "https"
            else {
                return nil
            }
            return url
        }
    }
}

public struct DetectedFileMention: Identifiable, Equatable, Hashable, Sendable {
    public let path: String
    public let line: Int?
    public let fileKind: TerminalFileKind

    public var id: String {
        if let line {
            return "\(path):\(line)"
        }
        return path
    }

    public var displayName: String {
        let base = (path as NSString).lastPathComponent
        let label = base.isEmpty ? path : base
        if let line {
            return "\(label):\(line)"
        }
        return label
    }

    public init(path: String, line: Int?, fileKind: TerminalFileKind? = nil) {
        self.path = path
        self.line = line
        self.fileKind = fileKind ?? TerminalFileKind(path: path)
    }
}

/// Detects URLs, `file://` links, `ToolCall(path:line)` citations, `path/to/file.ext:line`,
/// and `bare.ext` tokens in terminal or agent text, mirroring Rust's `terminal_targets`.
public enum TerminalLinks {
    private static let maxExtensionLength = 24

    private static let wellKnownBareExtensionlessFilenames: Set<String> = [
        "Makefile", "makefile", "GNUmakefile", "Dockerfile", "dockerfile",
        "Containerfile", "Justfile", "justfile", "Rakefile", "Gemfile",
        "Podfile", "Fastfile", "Brewfile", "Procfile", "Vagrantfile",
        "Jenkinsfile", "Caddyfile", "Taskfile", "Tiltfile", "Earthfile",
        "gradlew", "mvnw", "LICENSE", "LICENCE", "COPYING", "NOTICE",
        "AUTHORS", "CONTRIBUTORS", "README", "CHANGELOG", "CODEOWNERS",
        "OWNERS",
    ]

    public static func detect(in text: String) -> [DetectedTerminalLink] {
        let utf8 = text.utf8
        let endIndex = utf8.endIndex
        var targets: [DetectedTerminalLink] = []
        var index = utf8.startIndex
        var prevWasPathByte = false

        while index < endIndex {
            let byte = utf8[index]
            if byte < 0x20 || byte >= 0x7F {
                prevWasPathByte = false
                index = utf8.index(after: index)
                while index < endIndex && utf8[index] >= 0x80 {
                    index = utf8.index(after: index)
                }
                continue
            }

            if !isPathByte(byte) {
                prevWasPathByte = false
                index = utf8.index(after: index)
                continue
            }

            if !prevWasPathByte && (byte == UInt8(ascii: "h") || byte == UInt8(ascii: "f")) {
                if let urlEndIdx = urlEnd(in: text, from: index) {
                    let raw = text[index..<urlEndIdx]
                    let trimmed = trimTrailingPunctuation(raw)
                    if !trimmed.isEmpty {
                        if trimmed.hasPrefix("file://") {
                            let filePart = trimmed.dropFirst("file://".count)
                            let token = trimPathEndBytes(filePart)
                            let (path, line) = splitPathAndLine(token) ?? (String(token), nil)
                            if !path.isEmpty {
                                targets.append(
                                    DetectedTerminalLink(
                                        range: index..<trimmed.endIndex,
                                        matchedText: String(trimmed),
                                        kind: .path(path: path, line: line)
                                    )
                                )
                            }
                        } else {
                            targets.append(
                                DetectedTerminalLink(
                                    range: index..<trimmed.endIndex,
                                    matchedText: String(trimmed),
                                    kind: .url(String(trimmed))
                                )
                            )
                        }
                    }
                    index = urlEndIdx
                    prevWasPathByte = false
                    continue
                }
            }

            let runStart = index
            var runEnd = index
            var sawDot = false
            var sawSlash = false
            var allIdent = isAsciiAlphabetic(byte)

            while runEnd < endIndex {
                let b = utf8[runEnd]
                if !isPathByte(b) {
                    break
                }
                if b == UInt8(ascii: ".") {
                    sawDot = true
                    allIdent = false
                } else if b == UInt8(ascii: "/") {
                    sawSlash = true
                    allIdent = false
                } else if allIdent && !(isAsciiAlnum(b) || b == UInt8(ascii: "_")) {
                    allIdent = false
                }
                runEnd = utf8.index(after: runEnd)
            }

            if allIdent && runEnd < endIndex && utf8[runEnd] == UInt8(ascii: "(") && !prevWasPathByte {
                if let (callEnd, path, line) = toolCallTarget(in: text, from: runStart, parenAt: runEnd) {
                    targets.append(
                        DetectedTerminalLink(
                            range: runStart..<callEnd,
                            matchedText: String(text[runStart..<callEnd]),
                            kind: .path(path: path, line: line)
                        )
                    )
                    index = callEnd
                    prevWasPathByte = false
                    continue
                }
            }

            if !prevWasPathByte {
                let bareDotCall = !sawSlash && byte == UInt8(ascii: ".") && runEnd < endIndex && utf8[runEnd] == UInt8(ascii: "(")
                if !bareDotCall {
                    let token = trimPathEndBytes(text[runStart..<runEnd])
                    let firstPart = token.split(separator: ":", maxSplits: 1, omittingEmptySubsequences: false).first ?? token
                    let maybePath = sawDot
                        || sawSlash
                        || wellKnownBareExtensionlessFilenames.contains(String(firstPart))
                    if maybePath, let (path, line) = splitPathAndLine(token) {
                        targets.append(
                            DetectedTerminalLink(
                                range: runStart..<token.endIndex,
                                matchedText: String(token),
                                kind: .path(path: path, line: line)
                            )
                        )
                    }
                }
            }

            index = runEnd
            prevWasPathByte = runEnd > runStart
        }

        return targets
    }

    public static func uniqueFileMentions(in text: String) -> [DetectedFileMention] {
        var seen = Set<String>()
        var mentions: [DetectedFileMention] = []
        for target in detect(in: text) {
            guard case .path(let path, let line) = target.kind else { continue }
            let key = "\(path):\(line ?? 0)"
            guard seen.insert(key).inserted else { continue }
            mentions.append(DetectedFileMention(path: path, line: line))
        }
        return mentions
    }

    public static func fileURL(path: String, line: Int? = nil) -> URL? {
        guard !path.isEmpty else { return nil }
        var components = URLComponents()
        components.scheme = "operon-file"
        components.host = "open"
        var items = [URLQueryItem(name: "path", value: path)]
        if let line, line > 0 {
            items.append(URLQueryItem(name: "line", value: String(line)))
        }
        components.queryItems = items
        return components.url
    }

    public static func parseFileURL(_ url: URL) -> (path: String, line: Int?)? {
        guard url.scheme?.lowercased() == "operon-file",
              let components = URLComponents(url: url, resolvingAgainstBaseURL: false),
              let path = components.queryItems?.first(where: { $0.name == "path" })?.value,
              !path.isEmpty
        else {
            return nil
        }
        let line = components.queryItems?
            .first(where: { $0.name == "line" })?
            .value
            .flatMap(Int.init)
            .flatMap { $0 > 0 ? $0 : nil }
        return (path, line)
    }

    public static func formatByteCount(_ bytes: UInt64) -> String {
        if bytes < 1024 {
            return "\(bytes) B"
        }
        let kb = Double(bytes) / 1024.0
        if kb < 1024 {
            return String(format: "%.1f KB", kb)
        }
        let mb = kb / 1024.0
        return String(format: "%.1f MB", mb)
    }

    // MARK: - Private scanning helpers

    private static func isAsciiAlphabetic(_ byte: UInt8) -> Bool {
        (0x41...0x5A).contains(byte) || (0x61...0x7A).contains(byte)
    }

    private static func isAsciiDigit(_ byte: UInt8) -> Bool {
        (0x30...0x39).contains(byte)
    }

    private static func isAsciiAlnum(_ byte: UInt8) -> Bool {
        isAsciiAlphabetic(byte) || isAsciiDigit(byte)
    }

    private static func isPathByte(_ byte: UInt8) -> Bool {
        isAsciiAlnum(byte)
            || byte == UInt8(ascii: ".")
            || byte == UInt8(ascii: "/")
            || byte == UInt8(ascii: "_")
            || byte == UInt8(ascii: "-")
            || byte == UInt8(ascii: ":")
            || byte == UInt8(ascii: "~")
            || byte == UInt8(ascii: "+")
    }

    private static func urlEnd(in text: String, from start: String.Index) -> String.Index? {
        let slice = text[start...]
        let schemeLen: Int
        if slice.hasPrefix("https://") {
            schemeLen = 8
        } else if slice.hasPrefix("http://") {
            schemeLen = 7
        } else if slice.hasPrefix("file://") {
            schemeLen = 7
        } else {
            return nil
        }
        var pos = text.utf8.index(start, offsetBy: schemeLen)
        while pos < text.endIndex {
            if text[pos].isWhitespace {
                return pos
            }
            pos = text.index(after: pos)
        }
        return text.endIndex
    }

    private static func trimTrailingPunctuation(_ raw: Substring) -> Substring {
        var end = raw.endIndex
        while end > raw.startIndex {
            let prev = raw.index(before: end)
            let ch = raw[prev]
            if ch == "." || ch == "," || ch == ";" || ch == ":"
                || ch == ")" || ch == "]" || ch == ">" || ch == "\"" || ch == "'"
            {
                end = prev
            } else {
                break
            }
        }
        return raw[raw.startIndex..<end]
    }

    private static func trimPathEndBytes(_ raw: Substring) -> Substring {
        var end = raw.endIndex
        while end > raw.startIndex {
            let prev = raw.index(before: end)
            let ch = raw[prev]
            if ch == ":" || ch == "." || ch == "," || ch == ";" {
                end = prev
            } else {
                break
            }
        }
        return raw[raw.startIndex..<end]
    }

    private static func toolCallTarget(
        in text: String,
        from runStart: String.Index,
        parenAt parenStart: String.Index
    ) -> (String.Index, String, Int?)? {
        let toolLen = text.utf8.distance(from: runStart, to: parenStart)
        guard toolLen > 0 && toolLen <= 32 else { return nil }

        let utf8 = text.utf8
        let endIndex = utf8.endIndex
        var pos = utf8.index(after: parenStart)
        var depth = 1

        while pos < endIndex {
            let b = utf8[pos]
            if b == UInt8(ascii: "(") {
                depth += 1
            } else if b == UInt8(ascii: ")") {
                depth -= 1
                if depth == 0 {
                    break
                }
            } else if b == UInt8(ascii: "\n") || b == UInt8(ascii: "\r") {
                return nil
            }
            pos = utf8.index(after: pos)
        }
        guard pos < endIndex, depth == 0 else { return nil }

        let innerStart = utf8.index(after: parenStart)
        let inner = text[innerStart..<pos]
        let firstArg = inner.split(separator: ",", maxSplits: 1, omittingEmptySubsequences: false).first ?? inner
        let trimmedArg = firstArg.trimmingCharacters(in: .whitespaces)
        let unquoted = trimmedArg.trimmingCharacters(in: CharacterSet(charactersIn: "\"'`"))
            .trimmingCharacters(in: .whitespaces)
        let token = trimPathEndBytes(Substring(unquoted))
        guard let (path, line) = splitPathAndLine(token) else { return nil }
        return (utf8.index(after: pos), path, line)
    }

    private static func splitPathAndLine(_ token: Substring) -> (String, Int?)? {
        let parts = token.split(separator: ":", omittingEmptySubsequences: false)
        guard let first = parts.first else { return nil }
        let path = String(first)
        guard looksLikePath(path) else { return nil }
        let line: Int?
        if parts.count > 1, let parsed = Int(parts[1]), parsed > 0 {
            line = parsed
        } else {
            line = nil
        }
        return (path, line)
    }

    private static func looksLikePath(_ path: String) -> Bool {
        let clean = path.hasPrefix("file://") ? String(path.dropFirst("file://".count)) : path
        if clean.isEmpty || clean.contains("//") || clean.hasSuffix("/") {
            return false
        }
        if clean.contains(where: { ch in
            ch == "(" || ch == ")" || ch == "[" || ch == "]" || ch == "{" || ch == "}"
                || ch == "<" || ch == ">" || ch == "\"" || ch == "'" || ch == "`"
                || ch == "," || ch == ";" || ch == "\0"
        }) {
            return false
        }
        let hasSlash = clean.contains("/")
        let base: Substring
        if let slash = clean.lastIndex(of: "/") {
            base = clean[clean.index(after: slash)...]
        } else {
            base = Substring(clean)
        }
        if base.isEmpty || base == "." || base == ".." {
            return false
        }
        if base.hasPrefix(".") {
            let rest = base.dropFirst()
            let restBytes = rest.utf8
            return !rest.isEmpty
                && !rest.hasPrefix(".")
                && !rest.hasSuffix(".")
                && restBytes.allSatisfy { isAsciiAlnum($0) || $0 == UInt8(ascii: "_") || $0 == UInt8(ascii: "-") || $0 == UInt8(ascii: ".") }
                && restBytes.contains(where: isAsciiAlphabetic)
        }
        if let dot = base.lastIndex(of: ".") {
            let stem = base[..<dot]
            let ext = base[base.index(after: dot)...]
            let extBytes = ext.utf8
            if !stem.isEmpty
                && !extBytes.isEmpty
                && (hasSlash || extBytes.count <= maxExtensionLength)
                && extBytes.allSatisfy({ isAsciiAlnum($0) || $0 == UInt8(ascii: "_") || $0 == UInt8(ascii: "-") })
                && extBytes.contains(where: isAsciiAlphabetic)
            {
                return true
            }
        }
        if hasSlash {
            return base.contains(where: \.isLetter)
        }
        return wellKnownBareExtensionlessFilenames.contains(String(base))
    }
}
