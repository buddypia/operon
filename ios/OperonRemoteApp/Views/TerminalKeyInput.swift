import OperonRemoteKit
import SwiftUI
import UIKit

/// The keyboard a terminal needs (change 358): every key goes to the pane the
/// moment it is pressed — no field to fill and send — and a hardware keyboard's
/// arrows, Escape, Tab and Ctrl chords arrive as keys.
final class KeyCaptureView: UIView, UIKeyInput {
    var onInput: ((String) -> Void)?
    var onPaste: ((String) -> Void)?

    // UITextInputTraits: a terminal wants exactly what was typed.
    var autocorrectionType: UITextAutocorrectionType = .no
    var autocapitalizationType: UITextAutocapitalizationType = .none
    var spellCheckingType: UITextSpellCheckingType = .no
    var smartQuotesType: UITextSmartQuotesType = .no
    var smartDashesType: UITextSmartDashesType = .no
    var smartInsertDeleteType: UITextSmartInsertDeleteType = .no
    var keyboardType: UIKeyboardType = .asciiCapable
    var keyboardAppearance: UIKeyboardAppearance = .dark
    var returnKeyType: UIReturnKeyType = .default

    override var canBecomeFirstResponder: Bool { true }

    var hasText: Bool { true }

    func insertText(_ text: String) {
        onInput?(text == "\n" ? TerminalKeys.enter : text.replacingOccurrences(of: "\n", with: "\r"))
    }

    func deleteBackward() {
        onInput?(TerminalKeys.backspace)
    }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        if action == #selector(UIResponderStandardEditActions.paste(_:)) {
            return UIPasteboard.general.hasStrings
        }
        return super.canPerformAction(action, withSender: sender)
    }

    override func paste(_ sender: Any?) {
        guard let text = UIPasteboard.general.string, !text.isEmpty else { return }
        onPaste?(text)
    }

    override var keyCommands: [UIKeyCommand]? {
        var commands: [UIKeyCommand] = [
            command(UIKeyCommand.inputUpArrow, [], #selector(up)),
            command(UIKeyCommand.inputDownArrow, [], #selector(down)),
            command(UIKeyCommand.inputLeftArrow, [], #selector(left)),
            command(UIKeyCommand.inputRightArrow, [], #selector(right)),
            command(UIKeyCommand.inputEscape, [], #selector(escape)),
            command("\t", [], #selector(tab)),
            command("\t", .shift, #selector(backTab)),
            command("\r", .shift, #selector(shiftEnter)),
            command("v", .command, #selector(pasteCommand)),
        ]
        for letter in "abcdefghijklmnopqrstuvwxyz" {
            commands.append(command(String(letter), .control, #selector(control(_:))))
        }
        return commands
    }

    private func command(_ input: String, _ flags: UIKeyModifierFlags, _ action: Selector) -> UIKeyCommand {
        let command = UIKeyCommand(input: input, modifierFlags: flags, action: action)
        command.wantsPriorityOverSystemBehavior = true
        return command
    }

    @objc private func up() { onInput?(TerminalKeys.up) }
    @objc private func down() { onInput?(TerminalKeys.down) }
    @objc private func left() { onInput?(TerminalKeys.left) }
    @objc private func right() { onInput?(TerminalKeys.right) }
    @objc private func escape() { onInput?(TerminalKeys.escape) }
    @objc private func tab() { onInput?(TerminalKeys.tab) }
    @objc private func backTab() { onInput?(TerminalKeys.backTab) }
    @objc private func shiftEnter() { onInput?(TerminalKeys.shiftEnter) }
    @objc private func pasteCommand() { paste(nil) }
    @objc private func control(_ sender: UIKeyCommand) {
        guard let input = sender.input else { return }
        onInput?(TerminalKeys.modified(input, ctrl: true, alt: false))
    }
}

struct TerminalKeyInput: UIViewRepresentable {
    @Binding var isActive: Bool
    let onInput: (String) -> Void
    let onPaste: (String) -> Void

    func makeUIView(context: Context) -> KeyCaptureView {
        let view = KeyCaptureView()
        view.onInput = onInput
        view.onPaste = onPaste
        return view
    }

    func updateUIView(_ view: KeyCaptureView, context: Context) {
        view.onInput = onInput
        view.onPaste = onPaste
        DispatchQueue.main.async {
            if isActive && !view.isFirstResponder {
                view.becomeFirstResponder()
            } else if !isActive && view.isFirstResponder {
                view.resignFirstResponder()
            }
        }
    }
}
