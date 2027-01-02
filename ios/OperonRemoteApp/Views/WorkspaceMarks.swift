import CoreText
import ImageIO
import OperonRemoteKit
import SwiftUI

/// Loads bundled PNG/WebP icons reliably from Xcode folder references and
/// ensures the Phosphor glyph font is registered at runtime if Info.plist missed it.
enum BundleIconLoader {
    private static let cache: NSCache<NSString, UIImage> = {
        let cache = NSCache<NSString, UIImage>()
        cache.countLimit = 128
        return cache
    }()

    private static var fontRegistrationAttempted = false

    static func image(named name: String, ext: String, subdirectory: String?) -> UIImage? {
        let key = "\(subdirectory ?? "")/\(name).\(ext)" as NSString
        if let cached = cache.object(forKey: key) {
            return cached
        }
        var loaded: UIImage?
        if let url = Bundle.main.url(forResource: name, withExtension: ext, subdirectory: subdirectory) {
            if let source = CGImageSourceCreateWithURL(url as CFURL, nil),
               let cgImage = CGImageSourceCreateImageAtIndex(source, 0, nil) {
                loaded = UIImage(cgImage: cgImage)
            } else {
                loaded = UIImage(contentsOfFile: url.path)
            }
        }
        if loaded == nil {
            let full = subdirectory.map { "\($0)/\(name)" } ?? name
            loaded = UIImage(named: full) ?? UIImage(named: "\(full).\(ext)")
        }
        if let loaded {
            cache.setObject(loaded, forKey: key)
        }
        return loaded
    }

    static func ensurePhosphorFont() -> Bool {
        if UIFont(name: "Phosphor", size: 16) != nil {
            return true
        }
        if !fontRegistrationAttempted {
            fontRegistrationAttempted = true
            if let url = Bundle.main.url(forResource: "Phosphor", withExtension: "ttf") {
                CTFontManagerRegisterFontsForURL(url as CFURL, .process, nil)
            }
        }
        return UIFont(name: "Phosphor", size: 16) != nil
    }
}

/// These are the exact assets the Mac embeds. Never use an agent or project
/// name from the wire as an arbitrary file path.
struct AgentMark: View {
    let agent: String
    var size: CGFloat = 26

    private struct Spec {
        let subdirectory: String?
        let name: String
        let ext: String
        let needsDarkSurfaceBorder: Bool
    }

    private var spec: Spec? {
        switch AccountUsageFormat.canonicalAgentId(agent) {
        case "codex":
            return Spec(subdirectory: "agent-icons", name: "codex", ext: "png", needsDarkSurfaceBorder: false)
        case "claude":
            return Spec(subdirectory: "agent-icons", name: "claude-code", ext: "png", needsDarkSurfaceBorder: false)
        case "gemini":
            return Spec(subdirectory: "agent-icons", name: "antigravity", ext: "png", needsDarkSurfaceBorder: false)
        case "opencode":
            return Spec(subdirectory: "agent-icons", name: "opencode", ext: "png", needsDarkSurfaceBorder: true)
        case "grok":
            return Spec(subdirectory: "agent-icons", name: "grok", ext: "png", needsDarkSurfaceBorder: true)
        case "terminal", "existing terminal":
            return Spec(subdirectory: nil, name: "terminal-mark-128", ext: "png", needsDarkSurfaceBorder: false)
        default:
            return nil
        }
    }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: size * 0.22, style: .continuous)
        Group {
            if let spec,
               let image = BundleIconLoader.image(named: spec.name, ext: spec.ext, subdirectory: spec.subdirectory) {
                Image(uiImage: image)
                    .renderingMode(.original)
                    .resizable()
                    .scaledToFit()
                    .clipShape(shape)
                    .overlay {
                        if spec.needsDarkSurfaceBorder {
                            shape.strokeBorder(OperonPalette.textStrong.opacity(0.18), lineWidth: 0.75)
                        }
                    }
            } else {
                Image(systemName: "chevron.left.forwardslash.chevron.right")
                    .font(.system(size: size * 0.65, weight: .medium))
                    .foregroundStyle(OperonPalette.textMuted)
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

extension RemoteAppearance {
    var accent: Color? {
        guard let rgb, rgb.count == 3 else { return nil }
        return Color(red: Double(rgb[0]) / 255, green: Double(rgb[1]) / 255, blue: Double(rgb[2]) / 255)
    }
}

struct WorkspaceMark: View {
    let appearance: RemoteAppearance?
    let fallback: String
    var size: CGFloat = 30

    private static let previews: NSCache<NSString, UIImage> = {
        let cache = NSCache<NSString, UIImage>()
        cache.countLimit = 128
        return cache
    }()

    private var picture: UIImage? {
        if let name = appearance?.art {
            return BundleIconLoader.image(named: name, ext: "webp", subdirectory: "project-icons")
                ?? BundleIconLoader.image(named: name, ext: "png", subdirectory: "project-icons")
        }
        guard let png = appearance?.thumbnail else { return nil }
        if let cached = Self.previews.object(forKey: png as NSString) { return cached }
        guard let data = try? Data(base64UrlEncoded: png),
              let source = CGImageSourceCreateWithData(data as CFData, nil),
              CGImageSourceGetType(source) as String? == "public.png",
              let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              properties[kCGImagePropertyPixelWidth] as? Int == 36,
              properties[kCGImagePropertyPixelHeight] as? Int == 36,
              let image = UIImage(data: data) else { return nil }
        Self.previews.setObject(image, forKey: png as NSString)
        return image
    }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: size * 0.22, style: .continuous)
        let accent = appearance?.accent
        Group {
            if let picture {
                Image(uiImage: picture).renderingMode(.original).resizable().scaledToFit()
            } else if let glyph = appearance?.glyph, BundleIconLoader.ensurePhosphorFont() {
                Text(glyph).font(.custom("Phosphor", fixedSize: size * 0.68))
            } else {
                Image(systemName: fallback)
                    .font(.system(size: size * 0.56, weight: .medium))
            }
        }
        .foregroundStyle(accent ?? OperonPalette.textMuted)
        .frame(width: size, height: size)
        .background((accent ?? OperonPalette.textMuted).opacity(accent == nil ? 0.1 : 0.22), in: shape)
        .clipShape(shape)
        .overlay { shape.strokeBorder(accent?.opacity(0.8) ?? .clear, lineWidth: 1.5) }
        .accessibilityHidden(true)
    }
}

extension RemoteProjectEntry {
    var fallbackIcon: String { unsorted ? "tray" : "chevron.left.forwardslash.chevron.right" }
}

extension SessionStatusBucket {
    var label: String {
        switch self {
        case .waiting, .error: return String(localized: "要対応")
        case .working: return String(localized: "実行中")
        case .done: return String(localized: "アイドル")
        case .notStarted: return String(localized: "未開始")
        }
    }

    var symbol: String {
        switch self {
        case .waiting: return "exclamationmark.triangle"
        case .error: return "xmark.circle"
        case .working: return "arrow.triangle.2.circlepath"
        case .done: return "pause.circle"
        case .notStarted: return "record.circle"
        }
    }
}

extension RemoteSessionEntry {
    var bucket: SessionStatusBucket { SessionStatusBucket(state: state) }

    /// The word of its group, as on the Mac; the colour tells the state.
    var stateLabel: String { bucket.label }
}

/// Only a turn actually in progress moves. A plain shell can sit at its prompt
/// all day and has no status dot there on the Mac either.
struct SessionMark: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.scenePhase) private var scenePhase
    let session: RemoteSessionEntry
    var size: CGFloat = 26

    var body: some View {
        AgentMark(agent: session.agent, size: size)
            .overlay(alignment: .bottomTrailing) {
                if session.state != "at-prompt" || !["terminal", "existing terminal"].contains(session.agent) {
                    let side = max(13, size * 0.62)
                    Group {
                        if session.state == "working" && !reduceMotion && scenePhase == .active {
                            TurningArrows(pointSize: side * 0.66)
                        } else {
                            Image(systemName: session.bucket.symbol)
                        }
                    }
                    .font(.system(size: side * 0.66, weight: .bold))
                    .foregroundStyle(OperonPalette.onAccent)
                    .frame(width: side, height: side)
                    .background(OperonPalette.stateColor(session.state), in: Circle())
                    .overlay { Circle().stroke(OperonPalette.bgWindow, lineWidth: 1.5) }
                    .offset(x: 3, y: 3)
                }
            }
            .accessibilityHidden(true)
    }
}

/// Turned by Core Animation: a SwiftUI animation that never ends keeps the main
/// thread busy on every frame, for as long as one session is working.
private struct TurningArrows: UIViewRepresentable {
    let pointSize: CGFloat

    func makeUIView(context: Context) -> TurningImageView {
        let view = TurningImageView()
        view.tintColor = UIColor(OperonPalette.onAccent)
        view.contentMode = .center
        return view
    }

    func updateUIView(_ view: TurningImageView, context: Context) {
        guard view.pointSize != pointSize else { return }
        view.pointSize = pointSize
        view.image = UIImage(
            systemName: SessionStatusBucket.working.symbol,
            withConfiguration: UIImage.SymbolConfiguration(pointSize: pointSize, weight: .bold)
        )
    }

    func sizeThatFits(_ proposal: ProposedViewSize, uiView: TurningImageView, context: Context) -> CGSize? {
        uiView.intrinsicContentSize
    }
}

private final class TurningImageView: UIImageView {
    var pointSize: CGFloat = 0

    override func didMoveToWindow() {
        super.didMoveToWindow()
        guard window != nil, layer.animation(forKey: "turn") == nil else { return }
        let turn = CABasicAnimation(keyPath: "transform.rotation.z")
        turn.fromValue = 0
        turn.toValue = 2 * Double.pi
        turn.duration = 2.4
        turn.repeatCount = .infinity
        // Kept when the view leaves the screen and comes back.
        turn.isRemovedOnCompletion = false
        layer.add(turn, forKey: "turn")
    }
}

/// Official vendor marks matching the Mac popover's `draw_pool_icons`.
struct PoolAgentMarks: View {
    let pool: String
    var size: CGFloat = 14

    var body: some View {
        switch pool {
        case "Gemini":
            AgentMark(agent: "gemini", size: size)
        case "Claude/GPT":
            HStack(spacing: 2) {
                AgentMark(agent: "claude", size: size)
                AgentMark(agent: "codex", size: size)
            }
        case "Sonnet", "Opus", "Haiku":
            AgentMark(agent: "claude", size: size)
        default:
            EmptyView()
        }
    }
}

enum AccountBadgeSymbol {
    static func systemName(for kind: String?) -> String {
        switch kind {
        case "desktop": return "desktopcomputer"
        case "work": return "briefcase.fill"
        case "personal": return "house.fill"
        case "api": return "key.fill"
        case "team": return "person.2.fill"
        case "star": return "star.fill"
        case "shield": return "shield.fill"
        default: return "person.fill"
        }
    }
}

extension RemoteAccountUsageEntry {
    var accentColor: Color {
        if let rgb = accentRgb, rgb.count == 3 {
            return Color(red: Double(rgb[0]) / 255, green: Double(rgb[1]) / 255, blue: Double(rgb[2]) / 255)
        }
        return isApi ? OperonPalette.warning : OperonPalette.textMuted
    }
}

extension UsageSeverity {
    var color: Color {
        switch self {
        case .danger: return OperonPalette.danger
        case .warning: return OperonPalette.warning
        case .stale, .normal: return OperonPalette.textMuted
        }
    }
}

extension OperonPalette {
    static func usageColor(remaining: Double, stale: Bool) -> Color {
        RemoteAccountUsageEntry.severity(remaining: remaining, stale: stale).color
    }
}
