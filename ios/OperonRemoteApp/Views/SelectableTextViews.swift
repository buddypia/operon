import OperonRemoteKit
import SwiftUI
import UIKit

enum OperonClipboard {
    static let defaultExpiration: TimeInterval = 60

    /// Copies text to the iOS clipboard with a 60-second expiration and
    /// local-only flag so sensitive terminal output never syncs over Handoff.
    static func copyExpiring(_ text: String) {
        let expiration = Date().addingTimeInterval(defaultExpiration)
        UIPasteboard.general.setItems(
            [[UIPasteboard.typeAutomatic: text]],
            options: [
                .expirationDate: expiration,
                .localOnly: true,
            ]
        )
    }
}

enum TerminalAttributedText {
    static func build(lines: [[TerminalSpan]], fontSize: CGFloat, linkify: Bool = true) -> NSAttributedString {
        let result = NSMutableAttributedString()
        let defaultFg = UIColor(OperonPalette.fgTerminal)
        let defaultBg = UIColor(OperonPalette.bgTerminal)
        let regularFont = UIFont.monospacedSystemFont(ofSize: fontSize, weight: .regular)
        let boldFont = UIFont.monospacedSystemFont(ofSize: fontSize, weight: .bold)
        let italicFont = italicized(regularFont)
        let boldItalicFont = italicized(boldFont)
        let newlineAttrs: [NSAttributedString.Key: Any] = [
            .font: regularFont,
            .foregroundColor: defaultFg,
        ]

        for (index, line) in lines.enumerated() {
            let lineStart = result.length
            for span in line {
                let style = span.style
                var fg = style.foreground.map { UIColor(terminalColor($0)) } ?? defaultFg
                var bg = style.background.map { UIColor(terminalColor($0)) }
                if style.inverse {
                    let swapped = bg ?? defaultBg
                    bg = fg
                    fg = swapped
                }
                if style.dim {
                    fg = fg.withAlphaComponent(0.6)
                }
                let font: UIFont
                switch (style.bold, style.italic) {
                case (true, true): font = boldItalicFont
                case (true, false): font = boldFont
                case (false, true): font = italicFont
                case (false, false): font = regularFont
                }
                var attrs: [NSAttributedString.Key: Any] = [
                    .font: font,
                    .foregroundColor: fg,
                ]
                if let bg {
                    attrs[.backgroundColor] = bg
                }
                if style.underline {
                    attrs[.underlineStyle] = NSUnderlineStyle.single.rawValue
                }
                result.append(NSAttributedString(string: span.text, attributes: attrs))
            }
            if linkify {
                let lineText = line.map(\.text).joined()
                if !lineText.isEmpty {
                    for target in TerminalLinks.detect(in: lineText) {
                        guard let url = target.linkURL else { continue }
                        let localRange = NSRange(target.range, in: lineText)
                        guard localRange.location != NSNotFound, localRange.length > 0 else { continue }
                        let globalRange = NSRange(
                            location: lineStart + localRange.location,
                            length: localRange.length
                        )
                        result.addAttribute(.link, value: url, range: globalRange)
                        result.addAttribute(
                            .underlineStyle,
                            value: NSUnderlineStyle.single.rawValue,
                            range: globalRange
                        )
                        let linkColor: UIColor = switch target.kind {
                        case .path: UIColor(OperonPalette.accent)
                        case .url: UIColor(OperonPalette.info)
                        }
                        result.enumerateAttribute(.backgroundColor, in: globalRange) { bgValue, subRange, _ in
                            if bgValue == nil {
                                result.addAttribute(.foregroundColor, value: linkColor, range: subRange)
                            }
                        }
                    }
                }
            }
            if index + 1 < lines.count {
                result.append(NSAttributedString(string: "\n", attributes: newlineAttrs))
            }
        }
        return result
    }

    private static func italicized(_ font: UIFont) -> UIFont {
        let traits = font.fontDescriptor.symbolicTraits.union(.traitItalic)
        guard let descriptor = font.fontDescriptor.withSymbolicTraits(traits) else {
            return font
        }
        return UIFont(descriptor: descriptor, size: font.pointSize)
    }
}

struct TerminalRenderSnapshot: Equatable {
    let sessionId: String
    let lines: [[TerminalSpan]]
    let placeholder: String
    let fontSize: Double
    let wrapLines: Bool
}

/// TextKit 1 `UITextView` subclass for terminal output with native
/// range-selection handles. It never scrolls: `TerminalScrollView` gives it the
/// size of the whole text and scrolls it.
final class TerminalSelectableTextView: UITextView {
    var allowsPaste = false
    var onCopy: ((String) -> Void)?
    var onPaste: ((String) -> Void)?

    init() {
        let storage = NSTextStorage()
        let layoutManager = NSLayoutManager()
        let container = NSTextContainer(size: CGSize(width: 0, height: CGFloat.greatestFiniteMagnitude))
        container.lineFragmentPadding = 0
        layoutManager.addTextContainer(container)
        storage.addLayoutManager(layoutManager)
        super.init(frame: .zero, textContainer: container)
        isEditable = false
        isSelectable = true
        isScrollEnabled = false
        backgroundColor = UIColor(OperonPalette.bgTerminal)
        tintColor = UIColor(OperonPalette.accent)
        linkTextAttributes = [.underlineStyle: NSUnderlineStyle.single.rawValue]
        textContainerInset = UIEdgeInsets(top: 8, left: 8, bottom: 8, right: 8)
        textContainer.lineFragmentPadding = 0
        dataDetectorTypes = []
        autocorrectionType = .no
        spellCheckingType = .no
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        if action == #selector(UIResponderStandardEditActions.copy(_:)) {
            return selectedRange.length > 0
        }
        if action == #selector(UIResponderStandardEditActions.selectAll(_:)) {
            return !(text ?? "").isEmpty
        }
        if action == #selector(UIResponderStandardEditActions.paste(_:)) {
            return allowsPaste && UIPasteboard.general.hasStrings
        }
        if action == #selector(UIResponderStandardEditActions.cut(_:))
            || action == #selector(UIResponderStandardEditActions.delete(_:))
        {
            return false
        }
        return super.canPerformAction(action, withSender: sender)
    }

    override func copy(_ sender: Any?) {
        let source = attributedText?.string ?? ""
        if let range = Range(selectedRange, in: source) {
            let selected = String(source[range])
            if !selected.isEmpty, let onCopy {
                onCopy(selected)
                return
            }
        }
        super.copy(sender)
    }

    override func paste(_ sender: Any?) {
        guard allowsPaste, let text = UIPasteboard.general.string, !text.isEmpty else { return }
        onPaste?(text)
    }
}

/// Scrolls the terminal text both ways. `UITextView` cannot do this itself: it
/// keeps the view that draws the glyphs as wide as the screen whatever its
/// `contentSize` is, so all that lies to the right of the first screen stays
/// blank (change 432). Here the text view is as large as its text instead, and
/// UIKit draws only the tiles that are on screen.
final class TerminalScrollView: UIScrollView {
    let textView = TerminalSelectableTextView()
    var suppressesAutomaticScrollToVisible = false
    private(set) var wrapLines = false
    private var laidOutViewport: CGSize = .zero

    init() {
        super.init(frame: .zero)
        isDirectionalLockEnabled = false
        alwaysBounceVertical = true
        backgroundColor = UIColor(OperonPalette.bgTerminal)
        indicatorStyle = .white
        contentInsetAdjustmentBehavior = .never
        addSubview(textView)
        setWrapLines(false)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func setWrapLines(_ wrap: Bool) {
        wrapLines = wrap
        textView.textContainer.widthTracksTextView = wrap
        textView.textContainer.lineBreakMode = wrap ? .byCharWrapping : .byClipping
        showsHorizontalScrollIndicator = !wrap
        alwaysBounceHorizontal = !wrap
    }

    /// Gives the text view the size of its text, and at least the viewport's.
    func layoutText() {
        laidOutViewport = bounds.size
        guard bounds.width > 0 else { return }
        let inset = textView.textContainerInset
        let container = textView.textContainer
        container.size = CGSize(
            width: wrapLines ? max(1, bounds.width - inset.left - inset.right) : 100_000,
            height: CGFloat.greatestFiniteMagnitude
        )
        textView.layoutManager.ensureLayout(for: container)
        let used = textView.layoutManager.usedRect(for: container)
        let size = CGSize(
            width: wrapLines ? bounds.width : max(bounds.width, ceil(used.maxX) + inset.left + inset.right),
            height: max(bounds.height, ceil(used.maxY) + inset.top + inset.bottom)
        )
        textView.frame = CGRect(origin: .zero, size: size)
        contentSize = size
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        if bounds.size != laidOutViewport {
            layoutText()
        }
    }

    override func scrollRectToVisible(_ rect: CGRect, animated: Bool) {
        guard !suppressesAutomaticScrollToVisible else { return }
        super.scrollRectToVisible(rect, animated: animated)
    }

    func resolvedOffset(
        saved: CGPoint,
        followBottom: Bool,
        resetHorizontal: Bool = false
    ) -> CGPoint {
        let resolved = TerminalScrollOffset.resolved(
            saved: TerminalScrollOffset(x: Double(saved.x), y: Double(saved.y)),
            contentWidth: Double(contentSize.width),
            contentHeight: Double(contentSize.height),
            viewportWidth: Double(bounds.width),
            viewportHeight: Double(bounds.height),
            insetLeft: Double(adjustedContentInset.left),
            insetRight: Double(adjustedContentInset.right),
            insetTop: Double(adjustedContentInset.top),
            insetBottom: Double(adjustedContentInset.bottom),
            wrapLines: wrapLines,
            followBottom: followBottom,
            resetHorizontal: resetHorizontal
        )
        return CGPoint(x: resolved.x, y: resolved.y)
    }

    func scrollToBottom(animated: Bool) {
        let target = resolvedOffset(saved: contentOffset, followBottom: true)
        if abs(contentOffset.x - target.x) > 1 || abs(contentOffset.y - target.y) > 1 {
            setContentOffset(target, animated: animated)
        }
    }
}

struct SelectableTerminalOutputView: UIViewRepresentable {
    let sessionId: String
    let lines: [[TerminalSpan]]
    let placeholder: String
    let fontSize: Double
    let wrapLines: Bool
    let allowsFullControl: Bool
    let allowsPaste: Bool
    let isAlternateScreen: Bool
    let canRemoteScroll: Bool
    let hasMoreHistory: Bool
    let isLoadingHistory: Bool
    let historyPrependSerial: Int
    @Binding var follow: Bool
    @Binding var isSelecting: Bool
    let clearSelectionTrigger: Int
    let onFontSizeChange: (Double) -> Void
    let onTapToType: () -> Void
    let onCopy: (String) -> Void
    let onPaste: (String) -> Void
    let onRemoteScroll: (Int16) -> Void
    var onTapLink: ((URL) -> Void)? = nil
    let onReachTopForHistory: () -> Void
    let onTwoFingerScrolling: (Bool, Int16) -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(
            parent: self,
            initial: TerminalRenderSnapshot(
                sessionId: sessionId,
                lines: lines,
                placeholder: placeholder,
                fontSize: fontSize,
                wrapLines: wrapLines
            )
        )
    }

    func makeUIView(context: Context) -> TerminalScrollView {
        let scrollView = TerminalScrollView()
        scrollView.delegate = context.coordinator
        let textView = scrollView.textView
        textView.delegate = context.coordinator
        context.coordinator.scrollView = scrollView
        textView.allowsPaste = allowsPaste
        textView.onCopy = onCopy
        textView.onPaste = onPaste

        let pinch = UIPinchGestureRecognizer(
            target: context.coordinator,
            action: #selector(Coordinator.handlePinch(_:))
        )
        pinch.delegate = context.coordinator
        textView.addGestureRecognizer(pinch)
        context.coordinator.pinchRecognizer = pinch

        let twoFingerPan = UIPanGestureRecognizer(
            target: context.coordinator,
            action: #selector(Coordinator.handleTwoFingerPan(_:))
        )
        twoFingerPan.minimumNumberOfTouches = 2
        twoFingerPan.maximumNumberOfTouches = 2
        twoFingerPan.cancelsTouchesInView = false
        twoFingerPan.delegate = context.coordinator
        textView.addGestureRecognizer(twoFingerPan)
        context.coordinator.twoFingerPanRecognizer = twoFingerPan

        let tap = UITapGestureRecognizer(
            target: context.coordinator,
            action: #selector(Coordinator.handleTap(_:))
        )
        tap.numberOfTapsRequired = 1
        tap.cancelsTouchesInView = false
        tap.delegate = context.coordinator
        for existing in textView.gestureRecognizers ?? [] {
            if let otherTap = existing as? UITapGestureRecognizer,
               otherTap !== tap,
               otherTap.numberOfTapsRequired >= 2
            {
                tap.require(toFail: otherTap)
            }
        }
        textView.addGestureRecognizer(tap)

        let initial = TerminalRenderSnapshot(
            sessionId: sessionId,
            lines: lines,
            placeholder: placeholder,
            fontSize: fontSize,
            wrapLines: wrapLines
        )
        context.coordinator.apply(initial, to: scrollView, scrollToBottom: follow, resetHorizontal: true)
        return scrollView
    }

    func updateUIView(_ scrollView: TerminalScrollView, context: Context) {
        let coordinator = context.coordinator
        coordinator.parent = self
        let textView = scrollView.textView
        textView.allowsPaste = allowsPaste
        textView.onCopy = onCopy
        textView.onPaste = onPaste

        let snapshot = TerminalRenderSnapshot(
            sessionId: sessionId,
            lines: lines,
            placeholder: placeholder,
            fontSize: fontSize,
            wrapLines: wrapLines
        )

        if sessionId != coordinator.lastSessionId {
            coordinator.lastSessionId = sessionId
            coordinator.lastAlternateScreen = isAlternateScreen
            coordinator.lastClearTrigger = clearSelectionTrigger
            coordinator.lastHistoryPrependSerial = historyPrependSerial
            coordinator.lastTopFetchAt = nil
            coordinator.dragStartOffset = nil
            coordinator.scrollTracker.reset()
            coordinator.twoFingerAccumulator.reset()
            coordinator.clearSelection(in: scrollView)
            coordinator.gate.reset(to: snapshot)
            coordinator.apply(snapshot, to: scrollView, scrollToBottom: follow, resetHorizontal: true)
            coordinator.lastFollow = follow
            return
        }

        if isAlternateScreen != coordinator.lastAlternateScreen {
            coordinator.lastAlternateScreen = isAlternateScreen
            coordinator.scrollTracker.reset()
            coordinator.twoFingerAccumulator.reset()
        }

        if historyPrependSerial != coordinator.lastHistoryPrependSerial {
            coordinator.lastHistoryPrependSerial = historyPrependSerial
            let oldHeight = scrollView.contentSize.height
            let oldOffset = scrollView.contentOffset
            coordinator.gate.reset(to: snapshot)
            coordinator.apply(
                snapshot,
                to: scrollView,
                scrollToBottom: false,
                prependAnchor: (oldHeight: oldHeight, oldOffset: oldOffset)
            )
            coordinator.lastFollow = follow
            return
        }

        if clearSelectionTrigger != coordinator.lastClearTrigger {
            coordinator.lastClearTrigger = clearSelectionTrigger
            coordinator.clearSelection(in: scrollView)
            if let pending = coordinator.gate.setSelecting(false) {
                coordinator.apply(pending, to: scrollView, scrollToBottom: follow)
            } else if follow {
                scrollView.scrollToBottom(animated: false)
            }
            coordinator.lastFollow = follow
            return
        }

        var staleScrollFlush: TerminalRenderSnapshot?
        if coordinator.gate.isScrolling
            && !scrollView.isDragging
            && !scrollView.isDecelerating
            && !scrollView.isTracking
        {
            coordinator.dragStartOffset = nil
            staleScrollFlush = coordinator.gate.setScrolling(false)
        }
        if let next = coordinator.gate.receive(snapshot) ?? staleScrollFlush {
            coordinator.apply(next, to: scrollView, scrollToBottom: follow)
        } else if follow && !coordinator.lastFollow && !coordinator.gate.isPaused {
            scrollView.scrollToBottom(animated: true)
        }
        coordinator.lastFollow = follow
    }

    final class Coordinator: NSObject, UITextViewDelegate, UIGestureRecognizerDelegate {
        var parent: SelectableTerminalOutputView
        var gate: SelectionUpdateGate<TerminalRenderSnapshot>
        var scrollTracker = TerminalScrollTracker()
        var twoFingerAccumulator = TwoFingerScrollAccumulator()
        weak var scrollView: TerminalScrollView?
        weak var pinchRecognizer: UIPinchGestureRecognizer?
        weak var twoFingerPanRecognizer: UIPanGestureRecognizer?
        var lastSessionId: String
        var lastAlternateScreen: Bool
        var lastClearTrigger: Int
        var lastHistoryPrependSerial: Int
        var lastFollow: Bool
        var lastTopFetchAt: Date?
        var dragStartOffset: TerminalScrollOffset?
        private var isTwoFingerScrolling = false
        private var isPinching = false
        private var lastTwoFingerTranslationY: CGFloat = 0
        private var lockedTwoFingerOffset: CGPoint?
        private var applyGeneration: UInt64 = 0
        private var hadSelectionBeforeTap = false
        private var pinchBaseFontSize: Double?
        private var isUpdatingProgrammatically = false

        init(parent: SelectableTerminalOutputView, initial: TerminalRenderSnapshot) {
            self.parent = parent
            self.gate = SelectionUpdateGate(initial: initial)
            self.lastSessionId = parent.sessionId
            self.lastAlternateScreen = parent.isAlternateScreen
            self.lastClearTrigger = parent.clearSelectionTrigger
            self.lastHistoryPrependSerial = parent.historyPrependSerial
            self.lastFollow = parent.follow
        }

        func clearSelection(in scrollView: TerminalScrollView) {
            let savedOffset = scrollView.contentOffset
            isUpdatingProgrammatically = true
            scrollView.suppressesAutomaticScrollToVisible = true
            defer {
                scrollView.suppressesAutomaticScrollToVisible = false
                isUpdatingProgrammatically = false
            }
            scrollView.textView.selectedRange = NSRange(location: 0, length: 0)
            if abs(scrollView.contentOffset.x - savedOffset.x) > 0.5
                || abs(scrollView.contentOffset.y - savedOffset.y) > 0.5
            {
                scrollView.setContentOffset(savedOffset, animated: false)
            }
            setSelectingBinding(false)
        }

        func apply(
            _ snapshot: TerminalRenderSnapshot,
            to scrollView: TerminalScrollView,
            scrollToBottom: Bool,
            resetHorizontal: Bool = false,
            prependAnchor: (oldHeight: CGFloat, oldOffset: CGPoint)? = nil
        ) {
            applyGeneration &+= 1
            let generation = applyGeneration
            isUpdatingProgrammatically = true
            scrollView.suppressesAutomaticScrollToVisible = true
            defer {
                scrollView.suppressesAutomaticScrollToVisible = false
                isUpdatingProgrammatically = false
            }

            let textView = scrollView.textView
            let savedOffset = scrollView.contentOffset

            let built: NSAttributedString
            if snapshot.lines.isEmpty {
                built = NSAttributedString(
                    string: snapshot.placeholder,
                    attributes: [
                        .font: UIFont.monospacedSystemFont(ofSize: CGFloat(snapshot.fontSize), weight: .regular),
                        .foregroundColor: UIColor(OperonPalette.textMuted),
                    ]
                )
            } else {
                built = TerminalAttributedText.build(
                    lines: snapshot.lines,
                    fontSize: CGFloat(snapshot.fontSize)
                )
            }

            if textView.selectedRange != NSRange(location: 0, length: 0) {
                textView.selectedRange = NSRange(location: 0, length: 0)
            }
            if scrollView.wrapLines != snapshot.wrapLines {
                scrollView.setWrapLines(snapshot.wrapLines)
            }
            textView.textStorage.beginEditing()
            textView.textStorage.setAttributedString(built)
            textView.textStorage.endEditing()
            scrollView.layoutText()

            let target: CGPoint
            if let prependAnchor {
                let deltaY = max(0, scrollView.contentSize.height - prependAnchor.oldHeight)
                target = scrollView.resolvedOffset(
                    saved: CGPoint(x: prependAnchor.oldOffset.x, y: prependAnchor.oldOffset.y + deltaY),
                    followBottom: false
                )
            } else {
                target = scrollView.resolvedOffset(
                    saved: savedOffset,
                    followBottom: scrollToBottom,
                    resetHorizontal: resetHorizontal
                )
            }
            if abs(scrollView.contentOffset.x - target.x) > 0.5
                || abs(scrollView.contentOffset.y - target.y) > 0.5
            {
                scrollView.setContentOffset(target, animated: false)
            }

            if scrollToBottom {
                DispatchQueue.main.async { [weak scrollView] in
                    guard let scrollView,
                          self.applyGeneration == generation,
                          !self.gate.isPaused,
                          self.parent.follow,
                          !scrollView.isTracking,
                          !scrollView.isDragging,
                          !scrollView.isDecelerating
                    else { return }
                    self.isUpdatingProgrammatically = true
                    defer { self.isUpdatingProgrammatically = false }
                    scrollView.scrollToBottom(animated: false)
                }
            }
        }

        private func setSelectingBinding(_ selecting: Bool) {
            guard parent.isSelecting != selecting else { return }
            DispatchQueue.main.async {
                if self.parent.isSelecting != selecting {
                    self.parent.isSelecting = selecting
                }
            }
        }

        func textViewDidChangeSelection(_ textView: UITextView) {
            guard !isUpdatingProgrammatically, let scrollView else { return }
            let selecting = textView.selectedRange.length > 0
            setSelectingBinding(selecting)
            if let pending = gate.setSelecting(selecting) {
                apply(pending, to: scrollView, scrollToBottom: parent.follow)
            }
        }

        func textView(
            _ textView: UITextView,
            editMenuForTextIn range: NSRange,
            suggestedActions: [UIMenuElement]
        ) -> UIMenu? {
            guard parent.allowsPaste, UIPasteboard.general.hasStrings else { return nil }
            let pasteAction = UIAction(
                title: String(localized: "貼り付け"),
                image: UIImage(systemName: "doc.on.clipboard")
            ) { [weak textView] _ in
                textView?.paste(nil)
            }
            return UIMenu(children: suggestedActions + [pasteAction])
        }

        func scrollViewWillBeginDragging(_ scrollView: UIScrollView) {
            applyGeneration &+= 1
            dragStartOffset = TerminalScrollOffset(
                x: Double(scrollView.contentOffset.x),
                y: Double(scrollView.contentOffset.y)
            )
            _ = gate.setScrolling(true)
        }

        func scrollViewDidEndDragging(_ scrollView: UIScrollView, willDecelerate decelerate: Bool) {
            if !decelerate {
                finishUserScroll(in: scrollView)
            }
        }

        func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) {
            finishUserScroll(in: scrollView)
        }

        private func finishUserScroll(in scrollView: UIScrollView) {
            dragStartOffset = nil
            guard let pending = gate.setScrolling(false),
                  let terminal = scrollView as? TerminalScrollView
            else { return }
            apply(pending, to: terminal, scrollToBottom: parent.follow)
        }

        func scrollViewDidScroll(_ scrollView: UIScrollView) {
            // The text view reports here too; it does not scroll.
            guard scrollView === self.scrollView else { return }
            if isTwoFingerScrolling, let locked = lockedTwoFingerOffset, !isUpdatingProgrammatically {
                isUpdatingProgrammatically = true
                scrollView.setContentOffset(locked, animated: false)
                isUpdatingProgrammatically = false
                return
            }
            guard !isUpdatingProgrammatically,
                  !gate.isSelecting,
                  scrollView.isDragging || scrollView.isTracking
            else { return }
            if let dragStartOffset,
               TerminalScrollOffset.isHorizontalDrag(
                   from: dragStartOffset,
                   to: TerminalScrollOffset(
                       x: Double(scrollView.contentOffset.x),
                       y: Double(scrollView.contentOffset.y)
                   )
               )
            {
                return
            }
            let now = Date()
            if !parent.isAlternateScreen
                && parent.hasMoreHistory
                && !parent.isLoadingHistory
                && scrollView.contentOffset.y <= 40
            {
                let cooledDown = lastTopFetchAt.map { now.timeIntervalSince($0) >= 0.5 } ?? true
                if cooledDown {
                    lastTopFetchAt = now
                    let fetch = parent.onReachTopForHistory
                    DispatchQueue.main.async {
                        fetch()
                    }
                }
            }
            let insetTop = Double(scrollView.adjustedContentInset.top)
            let insetBottom = Double(scrollView.adjustedContentInset.bottom)
            let viewportHeight = Double(scrollView.bounds.height) - insetTop - insetBottom
            let topMinY = -(Double(scrollView.contentOffset.y) + insetTop)
            let bottomMaxY = topMinY + Double(scrollView.contentSize.height)
            switch scrollTracker.evaluate(
                topMinY: topMinY,
                bottomMaxY: bottomMaxY,
                viewportHeight: viewportHeight,
                padding: 0,
                alternateScreen: parent.isAlternateScreen,
                isFollowing: parent.follow,
                now: now
            ) {
            case .pauseFollow:
                if parent.follow {
                    DispatchQueue.main.async {
                        if self.parent.follow { self.parent.follow = false }
                    }
                }
            case .resumeFollow:
                if !parent.follow {
                    DispatchQueue.main.async {
                        if !self.parent.follow { self.parent.follow = true }
                    }
                }
            case .remoteScroll(let notches):
                if parent.canRemoteScroll {
                    let callback = parent.onRemoteScroll
                    DispatchQueue.main.async {
                        callback(notches)
                    }
                }
            case .none:
                break
            }
        }

        func textView(
            _ textView: UITextView,
            primaryActionFor textItem: UITextItem,
            defaultAction: UIAction
        ) -> UIAction? {
            if case .link(let url) = textItem.content, let onTapLink = parent.onTapLink {
                return UIAction { _ in
                    onTapLink(url)
                }
            }
            return defaultAction
        }

        func textView(
            _ textView: UITextView,
            menuConfigurationFor textItem: UITextItem,
            defaultMenu: UIMenu
        ) -> UITextItem.MenuConfiguration? {
            if case .link(let url) = textItem.content, url.scheme?.lowercased() == "operon-file" {
                return nil
            }
            return UITextItem.MenuConfiguration(menu: defaultMenu)
        }

        func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
            if gestureRecognizer === twoFingerPanRecognizer {
                return parent.isAlternateScreen && parent.canRemoteScroll && !isPinching
            }
            return true
        }

        func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
            if let textView = gestureRecognizer.view as? UITextView {
                hadSelectionBeforeTap = textView.selectedRange.length > 0
            }
            return true
        }

        func gestureRecognizer(
            _ gestureRecognizer: UIGestureRecognizer,
            shouldRecognizeSimultaneouslyWith otherGestureRecognizer: UIGestureRecognizer
        ) -> Bool {
            true
        }

        private func linkURL(at point: CGPoint, in textView: UITextView) -> URL? {
            guard let attributed = textView.attributedText, attributed.length > 0 else {
                return nil
            }
            var location = point
            location.x -= textView.textContainerInset.left
            location.y -= textView.textContainerInset.top
            guard location.x >= 0, location.y >= 0 else { return nil }

            let layoutManager = textView.layoutManager
            let textContainer = textView.textContainer
            layoutManager.ensureLayout(for: textContainer)

            var fraction: CGFloat = 0
            let index = layoutManager.characterIndex(
                for: location,
                in: textContainer,
                fractionOfDistanceBetweenInsertionPoints: &fraction
            )
            guard index < attributed.length else { return nil }
            let glyphIndex = layoutManager.glyphIndexForCharacter(at: index)
            var lineRange = NSRange(location: 0, length: 0)
            let lineRect = layoutManager.lineFragmentUsedRect(forGlyphAt: glyphIndex, effectiveRange: &lineRange)
            guard lineRect.contains(location) else { return nil }
            return attributed.attribute(.link, at: index, effectiveRange: nil) as? URL
        }

        @objc func handleTwoFingerPan(_ recognizer: UIPanGestureRecognizer) {
            guard let scrollView else { return }
            switch recognizer.state {
            case .began:
                guard parent.isAlternateScreen && parent.canRemoteScroll && !isPinching else { return }
                isTwoFingerScrolling = true
                lockedTwoFingerOffset = scrollView.contentOffset
                lastTwoFingerTranslationY = 0
                twoFingerAccumulator.reset()
                let notify = parent.onTwoFingerScrolling
                DispatchQueue.main.async {
                    notify(true, 0)
                }
            case .changed:
                guard isTwoFingerScrolling, !isPinching else { return }
                let translationY = recognizer.translation(in: scrollView).y
                let deltaY = Double(translationY - lastTwoFingerTranslationY)
                lastTwoFingerTranslationY = translationY
                if let notches = twoFingerAccumulator.consume(deltaY: deltaY, now: Date()) {
                    let scrollCb = parent.onRemoteScroll
                    let notify = parent.onTwoFingerScrolling
                    DispatchQueue.main.async {
                        scrollCb(notches)
                        notify(true, notches)
                    }
                }
            case .ended, .cancelled, .failed:
                guard isTwoFingerScrolling else { return }
                isTwoFingerScrolling = false
                lockedTwoFingerOffset = nil
                lastTwoFingerTranslationY = 0
                twoFingerAccumulator.reset()
                let notify = parent.onTwoFingerScrolling
                DispatchQueue.main.async {
                    notify(false, 0)
                }
            default:
                break
            }
        }

        @objc func handleTap(_ recognizer: UITapGestureRecognizer) {
            guard recognizer.state == .ended,
                  let textView = recognizer.view as? UITextView,
                  !hadSelectionBeforeTap,
                  textView.selectedRange.length == 0
            else { return }
            if linkURL(at: recognizer.location(in: textView), in: textView) != nil {
                return
            }
            guard parent.allowsFullControl else { return }
            parent.onTapToType()
        }

        @objc func handlePinch(_ recognizer: UIPinchGestureRecognizer) {
            switch recognizer.state {
            case .began:
                isPinching = true
                pinchBaseFontSize = parent.fontSize
            case .changed:
                if abs(recognizer.scale - 1.0) > 0.08 && isTwoFingerScrolling {
                    isTwoFingerScrolling = false
                    lockedTwoFingerOffset = nil
                    twoFingerAccumulator.reset()
                    let notify = parent.onTwoFingerScrolling
                    DispatchQueue.main.async {
                        notify(false, 0)
                    }
                }
                let base = pinchBaseFontSize ?? parent.fontSize
                let next = min(20, max(6, base * Double(recognizer.scale)))
                parent.onFontSizeChange(next)
            case .ended, .cancelled, .failed:
                isPinching = false
                pinchBaseFontSize = nil
            default:
                break
            }
        }
    }
}

struct InlineRenderSnapshot: Equatable {
    let text: String
    let font: UIFont
    let color: UIColor
    let wraps: Bool
    let linkify: Bool
}

final class SelectableInlineTextView: UITextView {
    var onCopy: ((String) -> Void)?

    init() {
        super.init(frame: .zero, textContainer: nil)
        isEditable = false
        isSelectable = true
        isScrollEnabled = false
        backgroundColor = .clear
        tintColor = UIColor(OperonPalette.accent)
        linkTextAttributes = [.underlineStyle: NSUnderlineStyle.single.rawValue]
        textContainerInset = .zero
        textContainer.lineFragmentPadding = 0
        dataDetectorTypes = []
        setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        setContentHuggingPriority(.required, for: .vertical)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        if action == #selector(UIResponderStandardEditActions.copy(_:)) {
            return selectedRange.length > 0
        }
        if action == #selector(UIResponderStandardEditActions.selectAll(_:)) {
            return !(text ?? "").isEmpty
        }
        if action == #selector(UIResponderStandardEditActions.cut(_:))
            || action == #selector(UIResponderStandardEditActions.delete(_:))
            || action == #selector(UIResponderStandardEditActions.paste(_:))
        {
            return false
        }
        return super.canPerformAction(action, withSender: sender)
    }

    override func copy(_ sender: Any?) {
        let source = text ?? ""
        if let range = Range(selectedRange, in: source) {
            let selected = String(source[range])
            if !selected.isEmpty, let onCopy {
                onCopy(selected)
                return
            }
        }
        super.copy(sender)
    }
}

/// Non-scrolling `UITextView` wrapper for agent messages, prompts, and diffs
/// so users get real iOS range-selection handles without breaking SwiftUI layout.
struct SelectableInlineText: UIViewRepresentable {
    let text: String
    let font: UIFont
    let color: UIColor
    var wraps: Bool = true
    var linkify: Bool = true
    var onCopy: ((String) -> Void)?
    var onSelectionChange: ((Bool) -> Void)?
    var onTapLink: ((URL) -> Void)?

    func makeCoordinator() -> Coordinator {
        Coordinator(
            parent: self,
            initial: InlineRenderSnapshot(text: text, font: font, color: color, wraps: wraps, linkify: linkify)
        )
    }

    func makeUIView(context: Context) -> SelectableInlineTextView {
        let view = SelectableInlineTextView()
        view.delegate = context.coordinator
        view.onCopy = onCopy
        context.coordinator.apply(
            InlineRenderSnapshot(text: text, font: font, color: color, wraps: wraps, linkify: linkify),
            to: view
        )
        return view
    }

    func updateUIView(_ view: SelectableInlineTextView, context: Context) {
        context.coordinator.parent = self
        view.onCopy = onCopy
        let snapshot = InlineRenderSnapshot(text: text, font: font, color: color, wraps: wraps, linkify: linkify)
        if let next = context.coordinator.gate.receive(snapshot) {
            context.coordinator.apply(next, to: view)
        }
    }

    static func dismantleUIView(_ uiView: SelectableInlineTextView, coordinator: Coordinator) {
        if coordinator.gate.isSelecting {
            coordinator.parent.onSelectionChange?(false)
        }
    }

    func sizeThatFits(
        _ proposal: ProposedViewSize,
        uiView: SelectableInlineTextView,
        context: Context
    ) -> CGSize? {
        if wraps, let width = proposal.width, width.isFinite {
            let clamped = max(1, width)
            uiView.textContainer.lineBreakMode = .byWordWrapping
            let fit = uiView.sizeThatFits(CGSize(width: clamped, height: CGFloat.greatestFiniteMagnitude))
            return CGSize(width: clamped, height: ceil(fit.height))
        }
        uiView.textContainer.lineBreakMode = .byClipping
        let fit = uiView.sizeThatFits(CGSize(width: CGFloat.greatestFiniteMagnitude, height: .greatestFiniteMagnitude))
        return CGSize(width: ceil(fit.width), height: ceil(fit.height))
    }

    final class Coordinator: NSObject, UITextViewDelegate {
        var parent: SelectableInlineText
        var gate: SelectionUpdateGate<InlineRenderSnapshot>
        private var isUpdatingProgrammatically = false

        init(parent: SelectableInlineText, initial: InlineRenderSnapshot) {
            self.parent = parent
            self.gate = SelectionUpdateGate(initial: initial)
        }

        func apply(_ snapshot: InlineRenderSnapshot, to view: SelectableInlineTextView) {
            isUpdatingProgrammatically = true
            defer { isUpdatingProgrammatically = false }
            view.textContainer.lineBreakMode = snapshot.wraps ? .byWordWrapping : .byClipping
            let attributed = NSMutableAttributedString(
                string: snapshot.text,
                attributes: [
                    .font: snapshot.font,
                    .foregroundColor: snapshot.color,
                ]
            )
            if snapshot.linkify {
                for target in TerminalLinks.detect(in: snapshot.text) {
                    guard let url = target.linkURL else { continue }
                    let range = NSRange(target.range, in: snapshot.text)
                    guard range.location != NSNotFound, range.length > 0 else { continue }
                    let linkColor: UIColor = switch target.kind {
                    case .path: UIColor(OperonPalette.accent)
                    case .url: UIColor(OperonPalette.info)
                    }
                    attributed.addAttributes(
                        [
                            .link: url,
                            .underlineStyle: NSUnderlineStyle.single.rawValue,
                            .foregroundColor: linkColor,
                        ],
                        range: range
                    )
                }
            }
            view.attributedText = attributed
            view.invalidateIntrinsicContentSize()
        }

        func textView(
            _ textView: UITextView,
            primaryActionFor textItem: UITextItem,
            defaultAction: UIAction
        ) -> UIAction? {
            if case .link(let url) = textItem.content, let onTapLink = parent.onTapLink {
                return UIAction { _ in
                    onTapLink(url)
                }
            }
            return defaultAction
        }

        func textView(
            _ textView: UITextView,
            menuConfigurationFor textItem: UITextItem,
            defaultMenu: UIMenu
        ) -> UITextItem.MenuConfiguration? {
            if case .link(let url) = textItem.content, url.scheme?.lowercased() == "operon-file" {
                return nil
            }
            return UITextItem.MenuConfiguration(menu: defaultMenu)
        }

        func textViewDidChangeSelection(_ textView: UITextView) {
            guard !isUpdatingProgrammatically, let inlineView = textView as? SelectableInlineTextView else { return }
            let selecting = inlineView.selectedRange.length > 0
            let changed = gate.isSelecting != selecting
            if let pending = gate.setSelecting(selecting) {
                apply(pending, to: inlineView)
            }
            if changed {
                let callback = parent.onSelectionChange
                DispatchQueue.main.async {
                    callback?(selecting)
                }
            }
        }
    }
}
