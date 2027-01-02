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

/// Turns terminal rows into text at one font size. What a style looks like is
/// worked out once and kept as the dictionary Core Foundation takes, so a run
/// costs no conversion.
final class TerminalTextBuilder {
    let fontSize: Double
    private let regularFont: UIFont
    private let boldFont: UIFont
    private let italicFont: UIFont
    private let boldItalicFont: UIFont
    private var attributes: [TerminalStyle: CFDictionary] = [:]

    private static let defaultFg = UIColor(OperonPalette.fgTerminal)
    private static let defaultBg = UIColor(OperonPalette.bgTerminal)
    private static let fileColor = UIColor(OperonPalette.accent)
    private static let webColor = UIColor(OperonPalette.info)

    init(fontSize: Double) {
        self.fontSize = fontSize
        regularFont = .monospacedSystemFont(ofSize: CGFloat(fontSize), weight: .regular)
        boldFont = .monospacedSystemFont(ofSize: CGFloat(fontSize), weight: .bold)
        italicFont = Self.italicized(regularFont)
        boldItalicFont = Self.italicized(boldFont)
    }

    /// The text of `rows`, a newline between each two.
    func text(
        of rows: ArraySlice<TerminalRow>,
        newlineBefore: Bool = false,
        newlineAfter: Bool = false
    ) -> NSAttributedString {
        var string = newlineBefore ? "\n" : ""
        for (index, row) in zip(rows.indices, rows) {
            for span in row.spans { string += span.text }
            if newlineAfter || index + 1 < rows.endIndex { string += "\n" }
        }
        let text = NSMutableAttributedString(string: string)
        text.beginEditing()
        // Newlines, and everything below that sets nothing else.
        set(attributes(for: TerminalStyle()), in: NSRange(location: 0, length: text.length), of: text)
        var at = newlineBefore ? 1 : 0
        for row in rows {
            var spanStart = at
            for span in row.spans {
                let length = span.text.utf16.count
                if span.style != TerminalStyle() {
                    set(attributes(for: span.style), in: NSRange(location: spanStart, length: length), of: text)
                }
                spanStart += length
            }
            for link in row.links {
                style(link, in: NSRange(location: at + link.range.location, length: link.range.length), of: text)
            }
            at += row.length + 1
        }
        text.endEditing()
        return text
    }

    func placeholder(_ string: String) -> NSAttributedString {
        NSAttributedString(
            string: string,
            attributes: [.font: regularFont, .foregroundColor: UIColor(OperonPalette.textMuted)]
        )
    }

    private func set(_ attributes: CFDictionary, in range: NSRange, of text: NSMutableAttributedString) {
        CFAttributedStringSetAttributes(
            text,
            CFRange(location: range.location, length: range.length),
            attributes,
            true
        )
    }

    private func style(_ link: TerminalRowLink, in range: NSRange, of text: NSMutableAttributedString) {
        text.addAttributes(
            [.link: link.url, .underlineStyle: NSUnderlineStyle.single.rawValue],
            range: range
        )
        text.enumerateAttribute(.backgroundColor, in: range) { background, part, _ in
            if background == nil {
                text.addAttribute(
                    .foregroundColor,
                    value: link.isFile ? Self.fileColor : Self.webColor,
                    range: part
                )
            }
        }
    }

    private func attributes(for style: TerminalStyle) -> CFDictionary {
        if let known = attributes[style] { return known }
        var fg = style.foreground.map { UIColor(terminalColor($0)) } ?? Self.defaultFg
        var bg = style.background.map { UIColor(terminalColor($0)) }
        if style.inverse {
            let swapped = bg ?? Self.defaultBg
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
        var made: [NSAttributedString.Key: Any] = [
            .font: font,
            .foregroundColor: fg,
        ]
        if let bg {
            made[.backgroundColor] = bg
        }
        if style.underline {
            made[.underlineStyle] = NSUnderlineStyle.single.rawValue
        }
        let dictionary = made as CFDictionary
        // A program that paints a 24-bit gradient has a style per cell.
        if attributes.count >= 1024 { attributes.removeAll(keepingCapacity: true) }
        attributes[style] = dictionary
        return dictionary
    }

    private static func italicized(_ font: UIFont) -> UIFont {
        let traits = font.fontDescriptor.symbolicTraits.union(.traitItalic)
        guard let descriptor = font.fontDescriptor.withSymbolicTraits(traits) else {
            return font
        }
        return UIFont(descriptor: descriptor, size: font.pointSize)
    }
}

/// Keeps a text storage equal to the frame shown in it by touching only the
/// rows that differ, which is also all that is laid out and drawn again.
final class TerminalTextRenderer {
    private var builder: TerminalTextBuilder?
    /// Nil while the storage holds no rows.
    private var shown: TerminalFrame?

    /// Returns the height of the lines taken off the top, which those below
    /// moved up by.
    @discardableResult
    func show(_ snapshot: TerminalRenderSnapshot, in storage: NSTextStorage) -> CGFloat {
        var removedHeight: CGFloat = 0
        let builder: TerminalTextBuilder
        if let current = self.builder, current.fontSize == snapshot.fontSize {
            builder = current
        } else {
            builder = TerminalTextBuilder(fontSize: snapshot.fontSize)
            self.builder = builder
            shown = nil
        }
        let frame = snapshot.frame
        if frame.rows.isEmpty {
            shown = nil
            storage.setAttributedString(builder.placeholder(snapshot.placeholder))
        } else if let shown {
            // One edit each: together they would count as one from the first
            // changed row to the last.
            for patch in frame.patches(from: shown) {
                if patch.range.location == 0, patch.rows.isEmpty, patch.range.length < storage.length,
                   let layout = storage.layoutManagers.first
                {
                    let firstKept = layout.glyphIndexForCharacter(at: patch.range.length)
                    removedHeight = layout.lineFragmentRect(forGlyphAt: firstKept, effectiveRange: nil).minY
                }
                storage.replaceCharacters(
                    in: patch.range,
                    with: builder.text(
                        of: frame.rows[patch.rows],
                        newlineBefore: patch.newlineBefore,
                        newlineAfter: patch.newlineAfter
                    )
                )
            }
            self.shown = frame
        } else {
            storage.setAttributedString(builder.text(of: frame.rows[...]))
            shown = frame
        }
        return removedHeight
    }
}

struct TerminalRenderSnapshot: Equatable {
    let sessionId: String
    let frame: TerminalFrame
    let placeholder: String
    let fontSize: Double
    let wrapLines: Bool
}

/// A text container whose lines are as wide as `setRoom` says. `UITextView`
/// gives its container a new size whenever its own frame changes, and any new
/// size throws away the layout of every line, so each new line of output laid
/// out the whole history again, three times.
final class TerminalTextContainer: NSTextContainer {
    override var size: CGSize {
        get { super.size }
        set {}
    }

    /// Whether the lines are laid out anew.
    func setRoom(_ room: CGSize) -> Bool {
        guard super.size != room else { return false }
        super.size = room
        return true
    }
}

/// TextKit 1 `UITextView` subclass for terminal output with native
/// range-selection handles. It never scrolls: `TerminalScrollView` gives it the
/// size of the whole text and scrolls it.
final class TerminalSelectableTextView: UITextView {
    let terminalContainer: TerminalTextContainer
    let canvas: TerminalRowCanvas
    var allowsPaste = false
    var onCopy: ((String) -> Void)?
    var onPaste: ((String) -> Void)?

    init() {
        let storage = NSTextStorage()
        let layoutManager = TerminalLayoutManager()
        let container = TerminalTextContainer(size: CGSize(width: 0, height: CGFloat.greatestFiniteMagnitude))
        container.lineFragmentPadding = 0
        layoutManager.addTextContainer(container)
        storage.addLayoutManager(layoutManager)
        terminalContainer = container
        let inset = UIEdgeInsets(top: 8, left: 8, bottom: 8, right: 8)
        let textOrigin = CGPoint(x: inset.left, y: inset.top)
        canvas = TerminalRowCanvas(layout: layoutManager, container: container, textOrigin: textOrigin)
        super.init(frame: .zero, textContainer: container)
        isEditable = false
        isSelectable = true
        isScrollEnabled = false
        backgroundColor = UIColor(OperonPalette.bgTerminal)
        tintColor = UIColor(OperonPalette.accent)
        linkTextAttributes = [.underlineStyle: NSUnderlineStyle.single.rawValue]
        textContainerInset = inset
        textContainer.lineFragmentPadding = 0
        dataDetectorTypes = []
        layoutManager.leftOutOrigin = textOrigin
        addSubview(canvas)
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
        textView.textContainer.lineBreakMode = wrap ? .byCharWrapping : .byClipping
        showsHorizontalScrollIndicator = !wrap
        alwaysBounceHorizontal = !wrap
    }

    /// Gives the text view the size of its text, and at least the viewport's.
    func layoutText() {
        laidOutViewport = bounds.size
        guard bounds.width > 0 else { return }
        let inset = textView.textContainerInset
        let container = textView.terminalContainer
        let room = CGSize(
            width: wrapLines ? max(1, bounds.width - inset.left - inset.right) : 100_000,
            height: CGFloat.greatestFiniteMagnitude
        )
        if container.setRoom(room) { textView.canvas.forgetRows() }
        textView.layoutManager.ensureLayout(for: container)
        let used = textView.layoutManager.usedRect(for: container)
        let size = CGSize(
            width: wrapLines ? bounds.width : max(bounds.width, ceil(used.maxX) + inset.left + inset.right),
            height: max(bounds.height, ceil(used.maxY) + inset.top + inset.bottom)
        )
        if textView.frame.size != size {
            textView.frame = CGRect(origin: .zero, size: size)
        }
        if contentSize != size {
            contentSize = size
        }
        setNeedsLayout()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        if bounds.size != laidOutViewport {
            layoutText()
        }
        textView.canvas.draw(visible: bounds)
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
    let frame: TerminalFrame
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

    private var snapshot: TerminalRenderSnapshot {
        TerminalRenderSnapshot(
            sessionId: sessionId,
            frame: frame,
            placeholder: placeholder,
            fontSize: fontSize,
            wrapLines: wrapLines
        )
    }

    func makeCoordinator() -> Coordinator {
        Coordinator(parent: self, initial: snapshot)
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

        context.coordinator.apply(snapshot, to: scrollView, scrollToBottom: follow, resetHorizontal: true)
        return scrollView
    }

    func updateUIView(_ scrollView: TerminalScrollView, context: Context) {
        let coordinator = context.coordinator
        coordinator.parent = self
        let textView = scrollView.textView
        textView.allowsPaste = allowsPaste
        textView.onCopy = onCopy
        textView.onPaste = onPaste

        let snapshot = snapshot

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
        private let renderer = TerminalTextRenderer()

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

            if textView.selectedRange != NSRange(location: 0, length: 0) {
                textView.selectedRange = NSRange(location: 0, length: 0)
            }
            if scrollView.wrapLines != snapshot.wrapLines {
                scrollView.setWrapLines(snapshot.wrapLines)
            }
            let removedHeight = renderer.show(snapshot, in: textView.textStorage)
            textView.canvas.show(snapshot.frame, fontSize: snapshot.fontSize)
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
                    saved: CGPoint(x: savedOffset.x, y: savedOffset.y - removedHeight),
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
            let attributed = textView.textStorage
            guard attributed.length > 0 else { return nil }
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
                // Another size lays out every line again: half points are enough.
                let next = (min(20, max(6, base * Double(recognizer.scale))) * 2).rounded() / 2
                if next != parent.fontSize { parent.onFontSizeChange(next) }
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

    /// Where the text stops being what `shown` drew, back to the start of that
    /// line: an agent adds to the end of what it said, and a link is found
    /// within its line.
    func firstChange(since shown: InlineRenderSnapshot?) -> String.Index {
        guard let shown, font == shown.font, color == shown.color, linkify == shown.linkify else {
            return text.startIndex
        }
        var line = text.utf8.startIndex
        var at = line
        for byte in shown.text.utf8 {
            guard at < text.utf8.endIndex, text.utf8[at] == byte else { break }
            at = text.utf8.index(after: at)
            if byte == UInt8(ascii: "\n") { line = at }
        }
        return line
    }
}

final class SelectableInlineTextView: UITextView {
    var onCopy: ((String) -> Void)?
    /// SwiftUI asks for the size several times for one change.
    private var sizes: [CGFloat: CGSize] = [:]
    private let content = NSTextContentStorage()
    private let layout = NSTextLayoutManager()
    private let room = TerminalTextContainer(size: .zero)

    init() {
        layout.textContainer = room
        content.addTextLayoutManager(layout)
        super.init(frame: .zero, textContainer: room)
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

    /// Setting it, even to what it is, throws the layout away.
    func setLineBreakMode(_ mode: NSLineBreakMode) {
        guard textContainer.lineBreakMode != mode else { return }
        textContainer.lineBreakMode = mode
        sizes = [:]
    }

    /// Everything from `location` on becomes `text`. What is before it keeps
    /// its layout.
    func replaceText(from location: Int, with text: NSAttributedString) {
        let length = textStorage.length
        textStorage.replaceCharacters(in: NSRange(location: location, length: length - location), with: text)
        sizes = [:]
        invalidateIntrinsicContentSize()
    }

    /// Measured in the room it is drawn in. `sizeThatFits` changes the room and
    /// puts it back, and each change lays the whole text out again.
    func size(fitting width: CGFloat) -> CGSize {
        if let size = sizes[width] { return size }
        _ = room.setRoom(CGSize(width: width, height: .greatestFiniteMagnitude))
        layout.ensureLayout(for: layout.documentRange)
        let size = layout.usageBoundsForTextContainer.size
        sizes[width] = size
        return size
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
            uiView.setLineBreakMode(.byWordWrapping)
            let fit = uiView.size(fitting: clamped)
            return CGSize(width: clamped, height: ceil(fit.height))
        }
        uiView.setLineBreakMode(.byClipping)
        let fit = uiView.size(fitting: .greatestFiniteMagnitude)
        return CGSize(width: ceil(fit.width), height: ceil(fit.height))
    }

    final class Coordinator: NSObject, UITextViewDelegate {
        var parent: SelectableInlineText
        var gate: SelectionUpdateGate<InlineRenderSnapshot>
        private var isUpdatingProgrammatically = false
        private var shown: InlineRenderSnapshot?

        init(parent: SelectableInlineText, initial: InlineRenderSnapshot) {
            self.parent = parent
            self.gate = SelectionUpdateGate(initial: initial)
        }

        func apply(_ snapshot: InlineRenderSnapshot, to view: SelectableInlineTextView) {
            isUpdatingProgrammatically = true
            defer { isUpdatingProgrammatically = false }
            view.setLineBreakMode(snapshot.wraps ? .byWordWrapping : .byClipping)
            let start = snapshot.firstChange(since: shown)
            shown = snapshot
            let changed = String(snapshot.text[start...])
            let attributed = NSMutableAttributedString(
                string: changed,
                attributes: [
                    .font: snapshot.font,
                    .foregroundColor: snapshot.color,
                ]
            )
            if snapshot.linkify {
                for target in TerminalLinks.detect(in: changed) {
                    guard let url = target.linkURL else { continue }
                    let range = NSRange(target.range, in: changed)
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
            view.replaceText(from: NSRange(..<start, in: snapshot.text).length, with: attributed)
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
