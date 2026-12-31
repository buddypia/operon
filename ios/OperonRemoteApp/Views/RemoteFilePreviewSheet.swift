import AVKit
import OperonRemoteKit
import PDFKit
import SwiftUI
import UIKit
import WebKit

enum RemoteFilePreviewMode: Equatable {
    case preview
    case source
    case share
}

struct RemoteFilePreviewRequest: Identifiable, Equatable {
    let id = UUID()
    let sessionId: String
    let path: String
    let line: Int?
    let fileKind: TerminalFileKind
    let initialMode: RemoteFilePreviewMode
}

enum RemoteFileTempStorage {
    private static var rootDirectory: URL {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("operon-remote-previews", isDirectory: true)
    }

    static func writeTempFile(data: Data, suggestedName: String) throws -> URL {
        let fm = FileManager.default
        try fm.createDirectory(at: rootDirectory, withIntermediateDirectories: true)
        let dir = rootDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try fm.createDirectory(at: dir, withIntermediateDirectories: true)

        let rawBase = (suggestedName as NSString).lastPathComponent
        let sanitized = rawBase
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "\\", with: "_")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let fileName = (sanitized.isEmpty || sanitized == "." || sanitized == "..") ? "file" : sanitized
        let fileURL = dir.appendingPathComponent(fileName, isDirectory: false)
        try data.write(to: fileURL, options: [.atomic, .completeFileProtection])
        return fileURL
    }

    static func removeItem(at url: URL?) {
        guard let url else { return }
        let parent = url.deletingLastPathComponent()
        if parent.deletingLastPathComponent().standardizedFileURL == rootDirectory.standardizedFileURL {
            try? FileManager.default.removeItem(at: parent)
        } else {
            try? FileManager.default.removeItem(at: url)
        }
    }

    static func purgeAll() {
        try? FileManager.default.removeItem(at: rootDirectory)
    }
}

struct RemoteFilePreviewSheet: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @Environment(\.dismiss) private var dismiss

    let request: RemoteFilePreviewRequest

    @State private var isLoading = true
    @State private var bytesLoaded: UInt64 = 0
    @State private var totalBytes: UInt64 = 0
    @State private var resolvedName: String = ""
    @State private var resolvedPath: String = ""
    @State private var resolvedKind: TerminalFileKind
    @State private var resolvedMimeType: String = ""
    @State private var isTextFile = false
    @State private var loadedText: String?
    @State private var loadedData: Data?
    @State private var loadedImage: UIImage?
    @State private var loadedPDF: PDFDocument?
    @State private var tempFileURL: URL?
    @State private var errorMessage: String?
    @State private var showHtmlSource: Bool
    @State private var sharePayload: ShareItem?
    @State private var copiedToast: String?
    /// The line a link points at is marked over the whole width.
    @State private var codeWidth: CGFloat = 0
    @State private var loadTask: Task<Void, Never>?
    @State private var loadToken = UUID()
    @State private var playerResetTrigger = 0

    init(request: RemoteFilePreviewRequest) {
        self.request = request
        _resolvedKind = State(initialValue: request.fileKind)
        _showHtmlSource = State(initialValue: request.initialMode == .source)
    }

    private var displayTitle: String {
        if !resolvedName.isEmpty { return resolvedName }
        let base = (request.path as NSString).lastPathComponent
        return base.isEmpty ? request.path : base
    }

    var body: some View {
        NavigationStack {
            Group {
                if isLoading {
                    loadingView
                } else if let errorMessage {
                    errorView(errorMessage)
                } else {
                    contentView
                }
            }
            .background(OperonPalette.bgWindow)
            .navigationTitle(displayTitle)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { toolbarContent }
            .overlay(alignment: .top) {
                if let copiedToast {
                    Label(copiedToast, systemImage: "checkmark")
                        .font(.caption.weight(.semibold))
                        .padding(.horizontal, 12)
                        .padding(.vertical, 7)
                        .background(OperonPalette.control, in: Capsule())
                        .foregroundStyle(OperonPalette.text)
                        .padding(.top, 12)
                        .allowsHitTesting(false)
                        .transition(.opacity)
                        .task(id: copiedToast) {
                            try? await Task.sleep(nanoseconds: 2_200_000_000)
                            if !Task.isCancelled { self.copiedToast = nil }
                        }
                }
            }
            .sheet(item: $sharePayload) { item in
                ActivityShareSheet(items: item.activityItems)
            }
        }
        .onAppear {
            startLoading()
        }
        .onDisappear {
            cleanupResources()
        }
        .onChange(of: manager.lockGeneration) { _, _ in
            cleanupResources()
            dismiss()
        }
    }

    private var loadingView: some View {
        VStack(spacing: 16) {
            Spacer()
            ProgressView()
                .controlSize(.large)
                .tint(OperonPalette.accent)
            Text("ファイルを読み込んでいます…")
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(OperonPalette.text)
            Text(request.path)
                .font(.caption.monospaced())
                .foregroundStyle(OperonPalette.textMuted)
                .lineLimit(2)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 24)
            if totalBytes > 0 {
                ProgressView(value: Double(min(bytesLoaded, totalBytes)), total: Double(max(totalBytes, 1)))
                    .tint(OperonPalette.accent)
                    .padding(.horizontal, 36)
                Text("\(TerminalLinks.formatByteCount(bytesLoaded)) / \(TerminalLinks.formatByteCount(totalBytes))")
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(OperonPalette.textMuted)
            }
            Button("キャンセル", role: .cancel) {
                cleanupResources()
                dismiss()
            }
            .buttonStyle(.target)
            Spacer()
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func errorView(_ message: String) -> some View {
        VStack(spacing: 14) {
            Spacer()
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.system(size: 36))
                .foregroundStyle(OperonPalette.danger)
            Text("ファイルを開けませんでした")
                .font(.headline)
                .foregroundStyle(OperonPalette.text)
            Text(message)
                .font(.footnote)
                .foregroundStyle(OperonPalette.textMuted)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 24)
            HStack(spacing: 12) {
                Button("再試行") {
                    startLoading()
                }
                .buttonStyle(.prominentTarget)
                Button("閉じる") {
                    cleanupResources()
                    dismiss()
                }
                .buttonStyle(.target)
            }
            Spacer()
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    @ViewBuilder
    private var contentView: some View {
        switch resolvedKind {
        case .html:
            if showHtmlSource, let text = loadedText ?? utf8FallbackText {
                codeTextView(text)
            } else if let html = loadedText ?? utf8FallbackText {
                SandboxedHTMLWebView(html: html)
            } else {
                binaryFallbackView
            }
        case .image:
            if let loadedImage {
                ZoomableImageView(image: loadedImage)
                    .background(OperonPalette.bgTerminal)
            } else if let text = loadedText ?? utf8FallbackText {
                codeTextView(text)
            } else {
                binaryFallbackView
            }
        case .pdf:
            if let loadedPDF {
                PDFKitView(document: loadedPDF)
            } else {
                binaryFallbackView
            }
        case .video, .audio:
            if let tempFileURL {
                MediaPlayerView(
                    url: tempFileURL,
                    isAudioOnly: resolvedKind == .audio,
                    resetTrigger: playerResetTrigger
                )
            } else {
                binaryFallbackView
            }
        case .markdown, .code:
            if let text = loadedText ?? utf8FallbackText {
                codeTextView(text)
            } else {
                binaryFallbackView
            }
        case .other:
            if let text = loadedText {
                codeTextView(text)
            } else {
                binaryFallbackView
            }
        }
    }

    private var utf8FallbackText: String? {
        guard let loadedData else { return nil }
        return String(data: loadedData, encoding: .utf8)
    }

    private func codeTextView(_ text: String) -> some View {
        let lines = text.components(separatedBy: "\n")
        return ScrollViewReader { proxy in
            ScrollView([.vertical, .horizontal]) {
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(Array(lines.enumerated()), id: \.offset) { idx, lineText in
                        let lineNumber = idx + 1
                        let isHighlighted = request.line == lineNumber
                        HStack(alignment: .top, spacing: 10) {
                            Text("\(lineNumber)")
                                .font(.caption2.monospaced())
                                .foregroundStyle(isHighlighted ? OperonPalette.accent : OperonPalette.textMuted)
                                .frame(minWidth: 38, alignment: .trailing)
                                .padding(.leading, 8)
                            Text(lineText.isEmpty ? " " : lineText)
                                .font(.caption.monospaced())
                                .foregroundStyle(OperonPalette.fgTerminal)
                                .textSelection(.enabled)
                                .fixedSize(horizontal: true, vertical: false)
                        }
                        .padding(.trailing, 16)
                        .padding(.vertical, 2)
                        .frame(minWidth: codeWidth, alignment: .leading)
                        .background(isHighlighted ? OperonPalette.accent.opacity(0.16) : Color.clear)
                        .id(lineNumber)
                    }
                }
                .padding(.vertical, 8)
            }
            .background(OperonPalette.bgTerminal)
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { codeWidth = $0 }
            .onAppear {
                if let targetLine = request.line, targetLine > 0, targetLine <= lines.count {
                    DispatchQueue.main.async {
                        proxy.scrollTo(targetLine, anchor: .center)
                    }
                }
            }
        }
    }

    private var binaryFallbackView: some View {
        VStack(spacing: 14) {
            Spacer()
            Image(systemName: resolvedKind.systemImage)
                .font(.system(size: 40))
                .foregroundStyle(OperonPalette.accent)
            Text(displayTitle)
                .font(.headline)
                .foregroundStyle(OperonPalette.text)
            Text("\(resolvedKind.displayBadge) · \(TerminalLinks.formatByteCount(totalBytes))")
                .font(.caption)
                .foregroundStyle(OperonPalette.textMuted)
            if !resolvedMimeType.isEmpty {
                Text(resolvedMimeType)
                    .font(.caption2.monospaced())
                    .foregroundStyle(OperonPalette.textMuted)
            }
            Button {
                openShareSheet()
            } label: {
                Label("共有 / 外部アプリで開く", systemImage: "square.and.arrow.up")
            }
            .buttonStyle(.prominentTarget)
            Spacer()
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    @ToolbarContentBuilder
    private var toolbarContent: some ToolbarContent {
        ToolbarItem(placement: .confirmationAction) {
            Button("閉じる") {
                cleanupResources()
                dismiss()
            }
        }
        ToolbarItemGroup(placement: .topBarLeading) {
            if !isLoading && errorMessage == nil {
                if resolvedKind == .html, (loadedText != nil || utf8FallbackText != nil) {
                    Button {
                        showHtmlSource.toggle()
                    } label: {
                        Label(
                            showHtmlSource ? String(localized: "プレビュー") : String(localized: "ソース"),
                            systemImage: showHtmlSource ? "safari" : "chevron.left.forwardslash.chevron.right"
                        )
                    }
                }
                if let text = loadedText ?? utf8FallbackText {
                    Button {
                        OperonClipboard.copyExpiring(text)
                        copiedToast = String(localized: "内容をコピーしました（60 秒後に自動消去）。")
                    } label: {
                        Label("コピー", systemImage: "doc.on.doc")
                    }
                }
                Button {
                    openShareSheet()
                } label: {
                    Label("共有", systemImage: "square.and.arrow.up")
                }
            }
        }
    }

    private func startLoading() {
        loadTask?.cancel()
        RemoteFileTempStorage.removeItem(at: tempFileURL)
        tempFileURL = nil
        loadedText = nil
        loadedData = nil
        loadedImage = nil
        loadedPDF = nil
        errorMessage = nil
        bytesLoaded = 0
        totalBytes = 0
        isLoading = true

        let token = UUID()
        loadToken = token

        loadTask = Task {
            do {
                var offset: UInt64 = 0
                var textBuffer = ""
                var binaryBuffer = Data()
                var firstChunk: RemoteFileChunkPayload?

                while !Task.isCancelled {
                    let chunk = try await manager.readRemoteFile(
                        sessionId: request.sessionId,
                        path: request.path,
                        offset: offset,
                        maxBytes: nil
                    )
                    if Task.isCancelled || loadToken != token { return }

                    if firstChunk == nil {
                        firstChunk = chunk
                        resolvedName = chunk.name
                        resolvedPath = chunk.path
                        resolvedKind = TerminalFileKind(wireKind: chunk.fileKind, path: chunk.path)
                        resolvedMimeType = chunk.mimeType
                        isTextFile = chunk.isText
                        totalBytes = chunk.totalBytes
                    }

                    if chunk.isText {
                        let piece = chunk.text ?? ""
                        textBuffer.append(piece)
                        bytesLoaded = chunk.nextOffset ?? UInt64(textBuffer.utf8.count)
                    } else {
                        if let b64 = chunk.dataB64, !b64.isEmpty {
                            guard let decoded = Data(base64Encoded: b64) else {
                                throw RemoteActionError(code: "INVALID_DATA", message: String(localized: "ファイルを読み込めませんでした。"))
                            }
                            binaryBuffer.append(decoded)
                        }
                        bytesLoaded = chunk.nextOffset ?? UInt64(binaryBuffer.count)
                    }
                    totalBytes = max(chunk.totalBytes, bytesLoaded)

                    guard let next = chunk.nextOffset, next > offset else {
                        break
                    }
                    offset = next
                }

                if Task.isCancelled || loadToken != token { return }

                if firstChunk?.isText == true {
                    loadedText = textBuffer
                } else {
                    loadedData = binaryBuffer
                    switch resolvedKind {
                    case .image:
                        loadedImage = UIImage(data: binaryBuffer)
                    case .pdf:
                        loadedPDF = PDFDocument(data: binaryBuffer)
                    case .video, .audio:
                        tempFileURL = try RemoteFileTempStorage.writeTempFile(
                            data: binaryBuffer,
                            suggestedName: displayTitle
                        )
                    default:
                        break
                    }
                }

                isLoading = false
                if request.initialMode == .share {
                    openShareSheet()
                }
            } catch is CancellationError {
                return
            } catch {
                guard loadToken == token else { return }
                isLoading = false
                errorMessage = error.localizedDescription
            }
        }
    }

    private func openShareSheet() {
        if let loadedImage {
            sharePayload = ShareItem(activityItems: [loadedImage])
            return
        }
        if let existing = tempFileURL {
            sharePayload = ShareItem(activityItems: [existing])
            return
        }
        let dataToWrite: Data?
        if let loadedData {
            dataToWrite = loadedData
        } else if let loadedText {
            dataToWrite = loadedText.data(using: .utf8)
        } else {
            dataToWrite = nil
        }
        if let dataToWrite,
           let url = try? RemoteFileTempStorage.writeTempFile(data: dataToWrite, suggestedName: displayTitle)
        {
            tempFileURL = url
            sharePayload = ShareItem(activityItems: [url])
        } else if let loadedText {
            sharePayload = ShareItem(activityItems: [loadedText])
        }
    }

    private func cleanupResources() {
        loadToken = UUID()
        loadTask?.cancel()
        loadTask = nil
        playerResetTrigger &+= 1
        RemoteFileTempStorage.removeItem(at: tempFileURL)
        tempFileURL = nil
    }
}

private struct ShareItem: Identifiable {
    let id = UUID()
    let activityItems: [Any]
}

private struct ActivityShareSheet: UIViewControllerRepresentable {
    let items: [Any]

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: items, applicationActivities: nil)
    }

    func updateUIViewController(_ uiViewController: UIActivityViewController, context: Context) {}
}

/// Sandboxed HTML viewer: disables JS by default and blocks all external network
/// navigation via `WKNavigationDelegate` and a `WKContentRuleList`.
private struct SandboxedHTMLWebView: UIViewRepresentable {
    let html: String

    func makeCoordinator() -> Coordinator {
        Coordinator()
    }

    func makeUIView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.defaultWebpagePreferences.allowsContentJavaScript = false
        config.mediaTypesRequiringUserActionForPlayback = .all

        let webView = WKWebView(frame: .zero, configuration: config)
        webView.navigationDelegate = context.coordinator
        webView.isOpaque = false
        webView.backgroundColor = UIColor(OperonPalette.bgWindow)
        context.coordinator.pendingHTML = html

        let blockRules = """
        [
          {
            "trigger": { "url-filter": ".*" },
            "action": { "type": "block" }
          }
        ]
        """
        WKContentRuleListStore.default().compileContentRuleList(
            forIdentifier: "operon-remote-html-sandbox",
            encodedContentRuleList: blockRules
        ) { [weak webView] list, _ in
            DispatchQueue.main.async {
                guard let webView else { return }
                guard let list else {
                    context.coordinator.ruleListReady = false
                    webView.stopLoading()
                    return
                }
                webView.configuration.userContentController.add(list)
                context.coordinator.ruleListReady = true
                let nextHTML = context.coordinator.pendingHTML ?? html
                context.coordinator.lastLoadedHTML = nextHTML
                webView.loadHTMLString(nextHTML, baseURL: nil)
            }
        }
        return webView
    }

    func updateUIView(_ webView: WKWebView, context: Context) {
        context.coordinator.pendingHTML = html
        guard context.coordinator.ruleListReady, context.coordinator.lastLoadedHTML != html else {
            return
        }
        context.coordinator.lastLoadedHTML = html
        webView.loadHTMLString(html, baseURL: nil)
    }

    final class Coordinator: NSObject, WKNavigationDelegate {
        var ruleListReady = false
        var pendingHTML: String?
        var lastLoadedHTML: String?

        func webView(
            _ webView: WKWebView,
            decidePolicyFor navigationAction: WKNavigationAction,
            decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
        ) {
            if let url = navigationAction.request.url,
               url.absoluteString == "about:blank",
               navigationAction.navigationType == .other
            {
                decisionHandler(.allow)
                return
            }
            decisionHandler(.cancel)
        }
    }
}

private struct ZoomableImageView: UIViewRepresentable {
    let image: UIImage

    func makeCoordinator() -> Coordinator {
        Coordinator()
    }

    func makeUIView(context: Context) -> UIScrollView {
        let scrollView = UIScrollView()
        scrollView.delegate = context.coordinator
        scrollView.minimumZoomScale = 1.0
        scrollView.maximumZoomScale = 6.0
        scrollView.showsVerticalScrollIndicator = false
        scrollView.showsHorizontalScrollIndicator = false
        scrollView.backgroundColor = UIColor(OperonPalette.bgTerminal)

        let imageView = UIImageView(image: image)
        imageView.contentMode = .scaleAspectFit
        imageView.translatesAutoresizingMaskIntoConstraints = false
        scrollView.addSubview(imageView)

        NSLayoutConstraint.activate([
            imageView.leadingAnchor.constraint(equalTo: scrollView.contentLayoutGuide.leadingAnchor),
            imageView.trailingAnchor.constraint(equalTo: scrollView.contentLayoutGuide.trailingAnchor),
            imageView.topAnchor.constraint(equalTo: scrollView.contentLayoutGuide.topAnchor),
            imageView.bottomAnchor.constraint(equalTo: scrollView.contentLayoutGuide.bottomAnchor),
            imageView.widthAnchor.constraint(equalTo: scrollView.frameLayoutGuide.widthAnchor),
            imageView.heightAnchor.constraint(equalTo: scrollView.frameLayoutGuide.heightAnchor),
        ])

        context.coordinator.imageView = imageView
        let doubleTap = UITapGestureRecognizer(
            target: context.coordinator,
            action: #selector(Coordinator.handleDoubleTap(_:))
        )
        doubleTap.numberOfTapsRequired = 2
        scrollView.addGestureRecognizer(doubleTap)
        context.coordinator.scrollView = scrollView
        return scrollView
    }

    func updateUIView(_ scrollView: UIScrollView, context: Context) {
        context.coordinator.imageView?.image = image
    }

    final class Coordinator: NSObject, UIScrollViewDelegate {
        weak var scrollView: UIScrollView?
        weak var imageView: UIImageView?

        func viewForZooming(in scrollView: UIScrollView) -> UIView? {
            imageView
        }

        @objc func handleDoubleTap(_ recognizer: UITapGestureRecognizer) {
            guard let scrollView else { return }
            if scrollView.zoomScale > 1.01 {
                scrollView.setZoomScale(1.0, animated: true)
            } else {
                let point = recognizer.location(in: imageView)
                let size = CGSize(
                    width: scrollView.bounds.width / 2.5,
                    height: scrollView.bounds.height / 2.5
                )
                let rect = CGRect(
                    x: point.x - size.width / 2,
                    y: point.y - size.height / 2,
                    width: size.width,
                    height: size.height
                )
                scrollView.zoom(to: rect, animated: true)
            }
        }
    }
}

private struct PDFKitView: UIViewRepresentable {
    let document: PDFDocument

    func makeUIView(context: Context) -> PDFView {
        let view = PDFView()
        view.autoScales = true
        view.displayMode = .singlePageContinuous
        view.displayDirection = .vertical
        view.backgroundColor = UIColor(OperonPalette.bgWindow)
        view.document = document
        return view
    }

    func updateUIView(_ view: PDFView, context: Context) {
        if view.document !== document {
            view.document = document
        }
    }
}

private struct MediaPlayerView: UIViewControllerRepresentable {
    let url: URL
    let isAudioOnly: Bool
    let resetTrigger: Int

    func makeCoordinator() -> Coordinator {
        Coordinator()
    }

    func makeUIViewController(context: Context) -> AVPlayerViewController {
        let controller = AVPlayerViewController()
        let player = AVPlayer(url: url)
        controller.player = player
        controller.allowsPictureInPicturePlayback = !isAudioOnly
        context.coordinator.currentURL = url
        context.coordinator.lastResetTrigger = resetTrigger
        return controller
    }

    func updateUIViewController(_ controller: AVPlayerViewController, context: Context) {
        if context.coordinator.lastResetTrigger != resetTrigger {
            context.coordinator.lastResetTrigger = resetTrigger
            controller.player?.pause()
            controller.player?.replaceCurrentItem(with: nil)
            controller.player = nil
            return
        }
        if context.coordinator.currentURL != url {
            context.coordinator.currentURL = url
            controller.player?.pause()
            controller.player = AVPlayer(url: url)
        }
    }

    static func dismantleUIViewController(_ controller: AVPlayerViewController, coordinator: Coordinator) {
        controller.player?.pause()
        controller.player?.replaceCurrentItem(with: nil)
        controller.player = nil
    }

    final class Coordinator {
        var currentURL: URL?
        var lastResetTrigger = 0
    }
}
