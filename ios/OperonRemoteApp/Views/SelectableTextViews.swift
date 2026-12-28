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
    static func build(lines: [[TerminalSpan]], fontSize: CGFloat) -> NSAttributedString {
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

/// TextKit 1 `UITextView` subclass for terminal output so horizontal panning
/// and native range-selection drag handles work reliably across lines.
final class TerminalSelectableTextView: UITextView {
    var allowsPaste = false
    var onCopy: ((String) -> Void)?
    var onPaste: ((String) -> Void)?
    private var lastLayoutSize: CGSize = .zero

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
        isScrollEnabled = true
        alwaysBounceVertical = true
        backgroundColor = UIColor(OperonPalette.bgTerminal)
        tintColor = UIColor(OperonPalette.accent)
        indicatorStyle = .white
        textContainerInset = UIEdgeInsets(top: 8, left: 8, bottom: 8, right: 8)
        textContainer.lineFragmentPadding = 0
        dataDetectorTypes = []
        autocorrectionType = .no
        spellCheckingType = .no
        contentInsetAdjustmentBehavior = .automatic
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        if !textContainer.widthTracksTextView && bounds.size != lastLayoutSize {
            updateUnwrappedContentSize()
        }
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

    func updateUnwrappedContentSize() {
        lastLayoutSize = bounds.size
        guard !textContainer.widthTracksTextView else { return }
        layoutManager.ensureLayout(for: textContainer)
        let used = layoutManager.usedRect(for: textContainer)
        let width = max(bounds.width, ceil(used.maxX) + textContainerInset.left + textContainerInset.right)
        let height = max(bounds.height, ceil(used.maxY) + textContainerInset.top + textContainerInset.bottom)
        let next = CGSize(width: width, height: height)
        if abs(contentSize.width - next.width) > 0.5 || abs(contentSize.height - next.height) > 0.5 {
            contentSize = next
        }
    }

    func scrollToBottom(animated: Bool) {
        layoutManager.ensureLayout(for: textContainer)
        if !textContainer.widthTracksTextView {
            updateUnwrappedContentSize()
        }
        let minOffsetY = -adjustedContentInset.top
        let maxOffsetY = contentSize.height - bounds.height + adjustedContentInset.bottom
        let targetY = max(minOffsetY, maxOffsetY)
        if abs(contentOffset.y - targetY) > 1 {
            setContentOffset(CGPoint(x: contentOffset.x, y: targetY), animated: animated)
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
    @Binding var follow: Bool
    @Binding var isSelecting: Bool
    let clearSelectionTrigger: Int
    let onFontSizeChange: (Double) -> Void
    let onTapToType: () -> Void
    let onCopy: (String) -> Void
    let onPaste: (String) -> Void
    let onRemoteScroll: (Int16) -> Void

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

    func makeUIView(context: Context) -> TerminalSelectableTextView {
        let textView = TerminalSelectableTextView()
        textView.delegate = context.coordinator
        textView.allowsPaste = allowsPaste
        textView.onCopy = onCopy
        textView.onPaste = onPaste

        let pinch = UIPinchGestureRecognizer(
            target: context.coordinator,
            action: #selector(Coordinator.handlePinch(_:))
        )
        textView.addGestureRecognizer(pinch)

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
        context.coordinator.apply(initial, to: textView, scrollToBottom: follow)
        return textView
    }

    func updateUIView(_ textView: TerminalSelectableTextView, context: Context) {
        let coordinator = context.coordinator
        coordinator.parent = self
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
            coordinator.scrollTracker.reset()
            coordinator.clearSelection(in: textView)
            coordinator.gate.reset(to: snapshot)
            coordinator.apply(snapshot, to: textView, scrollToBottom: follow)
            coordinator.lastFollow = follow
            return
        }

        if isAlternateScreen != coordinator.lastAlternateScreen {
            coordinator.lastAlternateScreen = isAlternateScreen
            coordinator.scrollTracker.reset()
        }

        if clearSelectionTrigger != coordinator.lastClearTrigger {
            coordinator.lastClearTrigger = clearSelectionTrigger
            coordinator.clearSelection(in: textView)
            if let pending = coordinator.gate.setSelecting(false) {
                coordinator.apply(pending, to: textView, scrollToBottom: follow)
            } else if follow {
                textView.scrollToBottom(animated: false)
            }
            coordinator.lastFollow = follow
            return
        }

        if let next = coordinator.gate.receive(snapshot) {
            coordinator.apply(next, to: textView, scrollToBottom: follow)
        } else if follow && !coordinator.lastFollow && !coordinator.gate.isSelecting {
            textView.scrollToBottom(animated: true)
        }
        coordinator.lastFollow = follow
    }

    final class Coordinator: NSObject, UITextViewDelegate, UIGestureRecognizerDelegate {
        var parent: SelectableTerminalOutputView
        var gate: SelectionUpdateGate<TerminalRenderSnapshot>
        var scrollTracker = TerminalScrollTracker()
        var lastSessionId: String
        var lastAlternateScreen: Bool
        var lastClearTrigger: Int
        var lastFollow: Bool
        private var hadSelectionBeforeTap = false
        private var pinchBaseFontSize: Double?
        private var isUpdatingProgrammatically = false

        init(parent: SelectableTerminalOutputView, initial: TerminalRenderSnapshot) {
            self.parent = parent
            self.gate = SelectionUpdateGate(initial: initial)
            self.lastSessionId = parent.sessionId
            self.lastAlternateScreen = parent.isAlternateScreen
            self.lastClearTrigger = parent.clearSelectionTrigger
            self.lastFollow = parent.follow
        }

        func clearSelection(in textView: TerminalSelectableTextView) {
            isUpdatingProgrammatically = true
            textView.selectedRange = NSRange(location: 0, length: 0)
            isUpdatingProgrammatically = false
            setSelectingBinding(false)
        }

        func apply(_ snapshot: TerminalRenderSnapshot, to textView: TerminalSelectableTextView, scrollToBottom: Bool) {
            isUpdatingProgrammatically = true
            defer { isUpdatingProgrammatically = false }

            if snapshot.wrapLines {
                textView.textContainer.widthTracksTextView = true
                textView.textContainer.size = CGSize(
                    width: max(1, textView.bounds.width - textView.textContainerInset.left - textView.textContainerInset.right),
                    height: CGFloat.greatestFiniteMagnitude
                )
                textView.textContainer.lineBreakMode = .byCharWrapping
                textView.showsHorizontalScrollIndicator = false
                textView.alwaysBounceHorizontal = false
            } else {
                textView.textContainer.widthTracksTextView = false
                textView.textContainer.size = CGSize(width: 100_000, height: CGFloat.greatestFiniteMagnitude)
                textView.textContainer.lineBreakMode = .byClipping
                textView.showsHorizontalScrollIndicator = true
                textView.alwaysBounceHorizontal = true
            }

            let savedOffset = textView.contentOffset
            if snapshot.lines.isEmpty {
                textView.attributedText = NSAttributedString(
                    string: snapshot.placeholder,
                    attributes: [
                        .font: UIFont.monospacedSystemFont(ofSize: CGFloat(snapshot.fontSize), weight: .regular),
                        .foregroundColor: UIColor(OperonPalette.textMuted),
                    ]
                )
            } else {
                textView.attributedText = TerminalAttributedText.build(
                    lines: snapshot.lines,
                    fontSize: CGFloat(snapshot.fontSize)
                )
            }

            if !snapshot.wrapLines {
                textView.updateUnwrappedContentSize()
            }

            if scrollToBottom {
                DispatchQueue.main.async { [weak textView] in
                    guard let textView, !self.gate.isSelecting, self.parent.follow else { return }
                    self.isUpdatingProgrammatically = true
                    textView.scrollToBottom(animated: false)
                    self.isUpdatingProgrammatically = false
                }
            } else {
                textView.setContentOffset(savedOffset, animated: false)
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
            guard !isUpdatingProgrammatically, let terminal = textView as? TerminalSelectableTextView else { return }
            let selecting = terminal.selectedRange.length > 0
            setSelectingBinding(selecting)
            if let pending = gate.setSelecting(selecting) {
                apply(pending, to: terminal, scrollToBottom: parent.follow)
            }
        }

        func textView(
            _ textView: UITextView,
            editMenuForTextIn range: NSRange,
            suggestedActions: [UIMenuElement]
        ) -> UIMenu? {
            guard parent.allowsPaste, UIPasteboard.general.hasStrings else { return nil }
            let pasteAction = UIAction(
                title: "貼り付け",
                image: UIImage(systemName: "doc.on.clipboard")
            ) { [weak textView] _ in
                textView?.paste(nil)
            }
            return UIMenu(children: suggestedActions + [pasteAction])
        }

        func scrollViewDidScroll(_ scrollView: UIScrollView) {
            guard !isUpdatingProgrammatically,
                  !gate.isSelecting,
                  scrollView.isDragging || scrollView.isTracking
            else { return }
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
                now: Date()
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

        @objc func handleTap(_ recognizer: UITapGestureRecognizer) {
            guard recognizer.state == .ended,
                  let textView = recognizer.view as? UITextView,
                  !hadSelectionBeforeTap,
                  textView.selectedRange.length == 0,
                  parent.allowsFullControl
            else { return }
            parent.onTapToType()
        }

        @objc func handlePinch(_ recognizer: UIPinchGestureRecognizer) {
            switch recognizer.state {
            case .began:
                pinchBaseFontSize = parent.fontSize
            case .changed:
                let base = pinchBaseFontSize ?? parent.fontSize
                let next = min(20, max(6, base * Double(recognizer.scale)))
                parent.onFontSizeChange(next)
            case .ended, .cancelled, .failed:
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
    var onCopy: ((String) -> Void)?
    var onSelectionChange: ((Bool) -> Void)?

    func makeCoordinator() -> Coordinator {
        Coordinator(
            parent: self,
            initial: InlineRenderSnapshot(text: text, font: font, color: color, wraps: wraps)
        )
    }

    func makeUIView(context: Context) -> SelectableInlineTextView {
        let view = SelectableInlineTextView()
        view.delegate = context.coordinator
        view.onCopy = onCopy
        context.coordinator.apply(
            InlineRenderSnapshot(text: text, font: font, color: color, wraps: wraps),
            to: view
        )
        return view
    }

    func updateUIView(_ view: SelectableInlineTextView, context: Context) {
        context.coordinator.parent = self
        view.onCopy = onCopy
        let snapshot = InlineRenderSnapshot(text: text, font: font, color: color, wraps: wraps)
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
            view.attributedText = NSAttributedString(
                string: snapshot.text,
                attributes: [
                    .font: snapshot.font,
                    .foregroundColor: snapshot.color,
                ]
            )
            view.invalidateIntrinsicContentSize()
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
