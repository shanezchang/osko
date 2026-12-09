import AppKit
import SwiftUI

enum LoadTheme {
    /// Precision emerald-teal for User CPU & primary diagnostic signal
    static func userCPU(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color(red: 0.24, green: 0.84, blue: 0.66)
            : Color(red: 0.05, green: 0.50, blue: 0.40)
    }

    /// Slightly cooler muted teal for E-Cores
    static func efficiencyCore(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color(red: 0.36, green: 0.74, blue: 0.78)
            : Color(red: 0.16, green: 0.48, blue: 0.56)
    }

    /// Warm amber-ochre for System/Kernel CPU, Power Watts, and Warning states
    static func systemCPU(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color(red: 0.96, green: 0.65, blue: 0.20)
            : Color(red: 0.80, green: 0.44, blue: 0.05)
    }

    /// Restrained coral-red for Critical / Leak / High CPU alerts
    static func critical(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color(red: 0.96, green: 0.41, blue: 0.38)
            : Color(red: 0.80, green: 0.20, blue: 0.19)
    }

    /// Cool steel-blue for App memory footprint
    static func memoryApp(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color(red: 0.40, green: 0.66, blue: 0.98)
            : Color(red: 0.14, green: 0.43, blue: 0.84)
    }

    /// Muted cyan-teal for Compressed memory
    static func memoryCompressed(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color(red: 0.22, green: 0.76, blue: 0.72)
            : Color(red: 0.07, green: 0.55, blue: 0.52)
    }

    /// Slate-indigo for GPU & secondary signals (no AI-neon purple!)
    static func gpuSlate(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color(red: 0.58, green: 0.68, blue: 0.82)
            : Color(red: 0.30, green: 0.41, blue: 0.56)
    }

    static func cpuBarColor(percent: Double, scheme: ColorScheme) -> Color {
        if percent >= 180 { return critical(scheme) }
        if percent >= 80 { return systemCPU(scheme) }
        return userCPU(scheme)
    }

    static func cardBackground(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color(red: 0.10, green: 0.115, blue: 0.13).opacity(0.52)
            : Color.white.opacity(0.58)
    }

    static func canvasBackground(_ scheme: ColorScheme) -> Color {
        Color.clear
    }

    static func hairline(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color.white.opacity(0.14)
            : Color.black.opacity(0.08)
    }

    static func topSpecular(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color.white.opacity(0.26)
            : Color.white.opacity(0.95)
    }

    static func selectionFill(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color.white.opacity(0.10)
            : Color.primary.opacity(0.065)
    }

    static func selectionBorder(_ scheme: ColorScheme) -> Color {
        scheme == .dark
            ? Color.white.opacity(0.16)
            : Color.primary.opacity(0.11)
    }

    static func runtimeTint(_ runtime: String, scheme: ColorScheme) -> Color {
        switch runtime {
        case "python": return memoryApp(scheme)
        case "node": return userCPU(scheme)
        case "rust", "swift": return systemCPU(scheme)
        case "docker": return memoryCompressed(scheme)
        case "tunnel": return gpuSlate(scheme)
        case "db": return critical(scheme)
        default: return Color.secondary
        }
    }
}

/// Translucent atmospheric 3x3 MeshGradient veil over macOS's `.thinMaterial` window backdrop.
/// Gives every Liquid Glass sidebar, toolbar, HUD capsule, and glass panel rich luminous color to refract.
struct AmbientCanvasBackdrop: View {
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let colors: [Color] = scheme == .dark
            ? [
                Color(red: 0.05, green: 0.11, blue: 0.16).opacity(0.45),
                Color(red: 0.05, green: 0.15, blue: 0.15).opacity(0.38),
                Color(red: 0.06, green: 0.18, blue: 0.16).opacity(0.48),
                Color(red: 0.06, green: 0.10, blue: 0.16).opacity(0.42),
                Color(red: 0.05, green: 0.08, blue: 0.11).opacity(0.34),
                Color(red: 0.08, green: 0.13, blue: 0.15).opacity(0.38),
                Color(red: 0.05, green: 0.07, blue: 0.10).opacity(0.44),
                Color(red: 0.07, green: 0.09, blue: 0.13).opacity(0.38),
                Color(red: 0.05, green: 0.11, blue: 0.14).opacity(0.45)
            ]
            : [
                Color(red: 0.84, green: 0.92, blue: 0.98).opacity(0.42),
                Color(red: 0.90, green: 0.96, blue: 0.96).opacity(0.34),
                Color(red: 0.82, green: 0.95, blue: 0.91).opacity(0.46),
                Color(red: 0.88, green: 0.92, blue: 0.97).opacity(0.36),
                Color(red: 0.95, green: 0.96, blue: 0.98).opacity(0.28),
                Color(red: 0.89, green: 0.95, blue: 0.94).opacity(0.36),
                Color(red: 0.92, green: 0.94, blue: 0.97).opacity(0.38),
                Color(red: 0.95, green: 0.95, blue: 0.97).opacity(0.32),
                Color(red: 0.87, green: 0.93, blue: 0.97).opacity(0.42)
            ]

        MeshGradient(
            width: 3,
            height: 3,
            points: [
                [0.0, 0.0], [0.5, 0.0], [1.0, 0.0],
                [0.0, 0.5], [0.5, 0.5], [1.0, 0.5],
                [0.0, 1.0], [0.5, 1.0], [1.0, 1.0]
            ],
            colors: colors
        )
        .ignoresSafeArea()
    }
}

/// True native macOS 26 Liquid Glass hero panel (20pt continuous squircle with real Metal refraction & specular lensing).
/// Group sibling `LiquidGlassPanel`s inside a `GlassEffectContainer` so they share a single GPU compositing pass.
struct LiquidGlassPanel<Content: View>: View {
    let padding: CGFloat
    let cornerRadius: CGFloat
    let tint: Color?
    let interactive: Bool
    @ViewBuilder let content: Content

    init(
        padding: CGFloat = 16,
        cornerRadius: CGFloat = 20,
        tint: Color? = nil,
        interactive: Bool = false,
        @ViewBuilder content: () -> Content
    ) {
        self.padding = padding
        self.cornerRadius = cornerRadius
        self.tint = tint
        self.interactive = interactive
        self.content = content()
    }

    var body: some View {
        let base: Glass = tint.map { .regular.tint($0.opacity(0.12)) } ?? .regular
        content
            .padding(padding)
            .glassEffect(
                interactive ? base.interactive() : base,
                in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
            )
    }
}

/// Translucent frosted content card (20pt squircle + crystalline specular rim) designed for dense scrolling tables & lists.
/// Keeps zero per-row backdrop blur so 120Hz scrolling stays silky while blending seamlessly with `LiquidGlassPanel`.
struct WorkbenchCard<Content: View>: View {
    @Environment(\.colorScheme) private var scheme
    let padding: CGFloat
    @ViewBuilder let content: Content

    init(padding: CGFloat = 16, @ViewBuilder content: () -> Content) {
        self.padding = padding
        self.content = content()
    }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 20, style: .continuous)
        content
            .padding(padding)
            .background {
                shape
                    .fill(LoadTheme.cardBackground(scheme))
                    .shadow(
                        color: Color.black.opacity(scheme == .dark ? 0.22 : 0.05),
                        radius: 6,
                        x: 0,
                        y: 2
                    )
            }
            .overlay {
                shape.strokeBorder(
                    LinearGradient(
                        colors: [
                            LoadTheme.topSpecular(scheme),
                            LoadTheme.hairline(scheme)
                        ],
                        startPoint: .top,
                        endPoint: .bottom
                    ),
                    lineWidth: 0.9
                )
            }
    }
}

/// Floating interactive Liquid Glass metric lens for pinned HUD decks (`.safeAreaInset(edge: .top)`).
struct GlassMetricLens: View {
    let label: String
    let value: String
    var icon: String? = nil
    var dotColor: Color? = nil
    var tint: Color? = nil
    var action: (() -> Void)? = nil

    var body: some View {
        let pill = HStack(spacing: 6) {
            if let dotColor {
                Circle()
                    .fill(dotColor)
                    .frame(width: 6.5, height: 6.5)
            } else if let icon {
                Image(systemName: icon)
                    .font(.system(size: 10.5, weight: .semibold))
                    .foregroundStyle(tint ?? .secondary)
            }
            Text(label)
                .font(.system(size: 11, weight: .medium))
                .foregroundStyle(.secondary)
            Text(value)
                .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                .foregroundStyle(.primary)
                .contentTransition(.numericText())
        }
        .padding(.horizontal, 11)
        .padding(.vertical, 6)
        .contentShape(Capsule())

        let baseGlass: Glass = tint.map { .regular.tint($0.opacity(0.14)) } ?? .regular
        if let action {
            Button(action: action) {
                pill
            }
            .buttonStyle(.plain)
            .glassEffect(baseGlass.interactive(), in: Capsule())
        } else {
            pill
                .glassEffect(baseGlass, in: Capsule())
        }
    }
}

/// Real macOS 26 Liquid Glass morphing segmented control powered by GlassEffectContainer + glassEffectID.
struct GlassSegmentedControl<Item: Hashable & Identifiable>: View {
    let items: [Item]
    @Binding var selection: Item
    let label: (Item) -> String
    var tint: Color? = nil

    @Environment(\.colorScheme) private var scheme
    @Namespace private var glassNS

    var body: some View {
        GlassEffectContainer(spacing: 2) {
            HStack(spacing: 2) {
                ForEach(items) { item in
                    let active = selection == item
                    let activeGlass: Glass = {
                        if let tint {
                            return .regular.tint(tint.opacity(0.16)).interactive()
                        }
                        return .regular.interactive()
                    }()
                    Button {
                        withAnimation(.snappy(duration: 0.24, extraBounce: 0.05)) {
                            selection = item
                        }
                    } label: {
                        Text(label(item))
                            .font(.system(size: 11.5, weight: active ? .semibold : .regular))
                            .foregroundStyle(active ? .primary : .secondary)
                            .padding(.horizontal, 11)
                            .padding(.vertical, 5)
                            .contentShape(Capsule())
                    }
                    .buttonStyle(.plain)
                    .glassEffect(active ? activeGlass : .identity, in: Capsule())
                    .glassEffectID(active ? "activeSegment" : "seg-\(String(describing: item.id))", in: glassNS)
                    .accessibilityAddTraits(active ? .isSelected : [])
                }
            }
            .padding(3)
            .background(
                Capsule()
                    .fill(Color.primary.opacity(scheme == .dark ? 0.10 : 0.055))
            )
        }
    }
}

/// Lightweight non-glass status pill safe for use inside scrolling content cards.
struct SubtleStatusPill: View {
    let text: String
    var tint: Color = .secondary

    var body: some View {
        Text(text)
            .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
            .foregroundStyle(tint)
            .padding(.horizontal, 8)
            .padding(.vertical, 2.5)
            .background(Capsule().fill(tint.opacity(0.12)))
    }
}

/// Real macOS 26 Liquid Glass status badge capsule — use ONLY in pinned non-scrolling bars.
struct GlassStatusPill: View {
    let text: String
    var icon: String? = nil
    var tint: Color? = nil
    var foreground: Color = .primary

    var body: some View {
        HStack(spacing: 4) {
            if let icon {
                Image(systemName: icon)
                    .font(.system(size: 10, weight: .semibold))
            }
            Text(text)
                .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
        }
        .foregroundStyle(foreground)
        .padding(.horizontal, 9)
        .padding(.vertical, 3.5)
        .glassEffect(
            tint.map { .regular.tint($0.opacity(0.18)) } ?? .regular,
            in: Capsule()
        )
    }
}

extension View {
    @ViewBuilder
    func nativeGlassCapsule(tint: Color? = nil, interactive: Bool = false) -> some View {
        let base: Glass = tint.map { .regular.tint($0.opacity(0.18)) } ?? .regular
        self.glassEffect(interactive ? base.interactive() : base, in: Capsule())
    }

    @ViewBuilder
    func nativeGlassCard(cornerRadius: CGFloat = 16, tint: Color? = nil, interactive: Bool = false) -> some View {
        let base: Glass = tint.map { .regular.tint($0.opacity(0.14)) } ?? .regular
        self.glassEffect(
            interactive ? base.interactive() : base,
            in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
        )
    }

    func softTopScrollEdge() -> some View {
        self.scrollEdgeEffectStyle(.soft, for: .top)
    }
}

/// Fritsch-Carlson Monotone Cubic Hermite Spline — smooth curves with zero overshoot.
enum MonotoneSpline {
    static func path(through points: [CGPoint]) -> Path {
        var path = Path()
        guard let first = points.first else { return path }
        path.move(to: first)
        guard points.count >= 2 else { return path }
        if points.count == 2 {
            path.addLine(to: points[1])
            return path
        }

        let n = points.count
        var dx = [CGFloat](repeating: 0, count: n - 1)
        var dy = [CGFloat](repeating: 0, count: n - 1)
        var slope = [CGFloat](repeating: 0, count: n - 1)

        for i in 0..<(n - 1) {
            dx[i] = max(0.001, points[i + 1].x - points[i].x)
            dy[i] = points[i + 1].y - points[i].y
            slope[i] = dy[i] / dx[i]
        }

        var tangent = [CGFloat](repeating: 0, count: n)
        tangent[0] = slope[0]
        tangent[n - 1] = slope[n - 2]

        for i in 1..<(n - 1) {
            let s0 = slope[i - 1]
            let s1 = slope[i]
            if s0 * s1 <= 0 {
                tangent[i] = 0
            } else {
                let w1 = 2 * dx[i] + dx[i - 1]
                let w2 = dx[i] + 2 * dx[i - 1]
                tangent[i] = (w1 + w2) / (w1 / s0 + w2 / s1)
            }
        }

        for i in 0..<(n - 1) {
            let p0 = points[i]
            let p1 = points[i + 1]
            let h = dx[i] / 3.0
            let c1 = CGPoint(x: p0.x + h, y: p0.y + tangent[i] * h)
            let c2 = CGPoint(x: p1.x - h, y: p1.y - tangent[i + 1] * h)
            path.addCurve(to: p1, control1: c1, control2: c2)
        }
        return path
    }
}

public enum MetricFormat {
    public static func percent(_ value: Double?, decimals: Int = 1) -> String {
        guard let value else { return "—" }
        return value.formatted(.number.precision(.fractionLength(decimals))) + "%"
    }

    public static func memory(_ bytes: UInt64?, approximate: Bool = false) -> String {
        guard let bytes else { return "—" }
        let prefix = approximate ? "≈" : ""
        if bytes == 0 { return "\(prefix)0 MiB" }
        if bytes >= 1_099_511_627_776 {
            let v = (Double(bytes) / 1_099_511_627_776.0).formatted(.number.precision(.fractionLength(2)))
            return "\(prefix)\(v) TiB"
        }
        if bytes >= 1_073_741_824 {
            let v = (Double(bytes) / 1_073_741_824.0).formatted(.number.precision(.fractionLength(1)))
            return "\(prefix)\(v) GiB"
        }
        if bytes >= 1_048_576 {
            let v = (Double(bytes) / 1_048_576.0).formatted(.number.precision(.fractionLength(1)))
            return "\(prefix)\(v) MiB"
        }
        let v = (Double(bytes) / 1024.0).formatted(.number.precision(.fractionLength(0)))
        return "\(prefix)\(v) KiB"
    }

    public static func storageDecimal(_ bytes: UInt64?) -> String {
        guard let bytes, bytes > 0 else { return "—" }
        if bytes >= 1_000_000_000_000 {
            let v = (Double(bytes) / 1_000_000_000_000.0).formatted(.number.precision(.fractionLength(2)))
            return "\(v) TB"
        }
        if bytes >= 1_000_000_000 {
            let v = (Double(bytes) / 1_000_000_000.0).formatted(.number.precision(.fractionLength(1)))
            return "\(v) GB"
        }
        let v = (Double(bytes) / 1_000_000.0).formatted(.number.precision(.fractionLength(0)))
        return "\(v) MB"
    }

    public static func signedMemory(_ delta: Int64) -> String {
        let sign = delta >= 0 ? "+" : "-"
        let absVal = UInt64(delta == Int64.min ? UInt64(Int64.max) : UInt64(abs(delta)))
        return sign + memory(absVal)
    }

    public static func compactMemory(_ bytes: UInt64?) -> String {
        guard let bytes else { return "—" }
        if bytes >= 1_073_741_824 {
            let v = (Double(bytes) / 1_073_741_824.0).formatted(.number.precision(.fractionLength(1)))
            return "\(v)G"
        }
        let v = (Double(bytes) / 1_048_576.0).formatted(.number.precision(.fractionLength(0)))
        return "\(v)M"
    }

    public static func rate(_ bytesPerSec: Double) -> String {
        if bytesPerSec >= 1_073_741_824 {
            return (bytesPerSec / 1_073_741_824.0).formatted(.number.precision(.fractionLength(1))) + " GB/s"
        }
        if bytesPerSec >= 1_048_576 {
            return (bytesPerSec / 1_048_576.0).formatted(.number.precision(.fractionLength(1))) + " MB/s"
        }
        if bytesPerSec >= 1024 {
            return (bytesPerSec / 1024.0).formatted(.number.precision(.fractionLength(0))) + " KB/s"
        }
        return "0 KB/s"
    }

    public static func pid(_ pid: Int32) -> String {
        String(pid)
    }

    public static func duration(_ seconds: UInt64) -> String {
        if seconds >= 86_400 { return "\(seconds / 86_400)d \((seconds % 86_400) / 3600)h" }
        if seconds >= 3600 { return "\(seconds / 3600)h \((seconds % 3600) / 60)m" }
        if seconds >= 60 { return "\(seconds / 60)m \(seconds % 60)s" }
        return "\(seconds)s"
    }

    @MainActor
    public static func relativeAgo(fromUnix ts: Int64) -> String {
        let diff = max(0, Int64(Date().timeIntervalSince1970) - ts)
        if diff < 60 { return L("\(diff)s ago", "\(diff) 秒前") }
        if diff < 3600 { return L("\(diff / 60)m ago", "\(diff / 60) 分钟前") }
        if diff < 86_400 { return L("\(diff / 3600)h ago", "\(diff / 3600) 小时前") }
        return L("\(diff / 86_400)d ago", "\(diff / 86_400) 天前")
    }

    private static let hmFormatter: DateFormatter = {
        let df = DateFormatter()
        df.locale = Locale(identifier: "en_US_POSIX")
        df.timeZone = .autoupdatingCurrent
        df.dateFormat = "HH:mm"
        return df
    }()

    private static let hmsFormatter: DateFormatter = {
        let df = DateFormatter()
        df.locale = Locale(identifier: "en_US_POSIX")
        df.timeZone = .autoupdatingCurrent
        df.dateFormat = "HH:mm:ss"
        return df
    }()

    private static let mdhmFormatter: DateFormatter = {
        let df = DateFormatter()
        df.locale = Locale(identifier: "en_US_POSIX")
        df.timeZone = .autoupdatingCurrent
        df.dateFormat = "MM-dd HH:mm"
        return df
    }()

    public static func clockHM(_ ts: Int64) -> String {
        hmFormatter.string(from: Date(timeIntervalSince1970: TimeInterval(ts)))
    }

    public static func clockHMS(_ ts: Int64) -> String {
        hmsFormatter.string(from: Date(timeIntervalSince1970: TimeInterval(ts)))
    }

    public static func clockMDHM(_ ts: Int64) -> String {
        mdhmFormatter.string(from: Date(timeIntervalSince1970: TimeInterval(ts)))
    }
}

struct AppIconView: View, Equatable {
    let bundlePath: String?
    let category: String
    let size: CGFloat

    @MainActor private static let cache: NSCache<NSString, NSImage> = {
        let c = NSCache<NSString, NSImage>()
        c.countLimit = 160
        return c
    }()

    var body: some View {
        Group {
            if let bundlePath {
                Image(nsImage: cachedIcon(for: bundlePath))
                    .resizable()
                    .interpolation(.medium)
            } else {
                Image(systemName: category == "system" ? "cpu" : "terminal")
                    .font(.system(size: size * 0.52, weight: .medium))
                    .foregroundStyle(.secondary)
                    .frame(width: size, height: size)
                    .background(
                        RoundedRectangle(cornerRadius: size * 0.24, style: .continuous)
                            .fill(Color.primary.opacity(0.06))
                    )
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }

    private func cachedIcon(for path: String) -> NSImage {
        let key = path as NSString
        if let hit = Self.cache.object(forKey: key) { return hit }
        let icon = NSWorkspace.shared.icon(forFile: path)
        icon.size = NSSize(width: 64, height: 64)
        Self.cache.setObject(icon, forKey: key)
        return icon
    }
}

/// GPU-accelerated micro horizontal bar (no GeometryReader inside table rows!).
struct MicroMetricBar: View {
    let ratio: Double
    let color: Color
    let width: CGFloat
    let height: CGFloat

    init(ratio: Double, color: Color, width: CGFloat = 54, height: CGFloat = 5) {
        self.ratio = ratio
        self.color = color
        self.width = width
        self.height = height
    }

    var body: some View {
        ZStack(alignment: .leading) {
            Capsule(style: .continuous)
                .fill(Color.primary.opacity(0.08))
            Capsule(style: .continuous)
                .fill(color)
                .scaleEffect(x: max(0.02, min(1.0, ratio)), y: 1.0, anchor: .leading)
        }
        .frame(width: width, height: height)
        .clipShape(Capsule(style: .continuous))
    }
}

/// Smooth miniature sparkline using Fritsch-Carlson MonotoneSpline.
struct MiniSparkline: View, Equatable {
    let values: [Double]
    let minVal: Double?
    let maxVal: Double?
    let color: Color
    let filled: Bool

    nonisolated static func == (lhs: MiniSparkline, rhs: MiniSparkline) -> Bool {
        lhs.values == rhs.values
            && lhs.minVal == rhs.minVal
            && lhs.maxVal == rhs.maxVal
            && lhs.color == rhs.color
            && lhs.filled == rhs.filled
    }

    init(values: [Double], minVal: Double? = nil, maxVal: Double? = nil, color: Color, filled: Bool = true) {
        self.values = values
        self.minVal = minVal
        self.maxVal = maxVal
        self.color = color
        self.filled = filled
    }

    var body: some View {
        Canvas { ctx, size in
            guard values.count >= 2, size.width > 4, size.height > 4 else { return }
            let lo = minVal ?? (values.min() ?? 0)
            let hiRaw = maxVal ?? (values.max() ?? 1)
            let hi = max(hiRaw, lo + 0.001)
            let span = hi - lo

            let pts: [CGPoint] = values.enumerated().map { idx, val in
                let x = size.width * CGFloat(idx) / CGFloat(values.count - 1)
                let norm = max(0, min(1, (val - lo) / span))
                let y = size.height - 2 - CGFloat(norm) * (size.height - 4)
                return CGPoint(x: x, y: y)
            }

            let linePath = MonotoneSpline.path(through: pts)
            if filled, let first = pts.first, let last = pts.last {
                var fillPath = linePath
                fillPath.addLine(to: CGPoint(x: last.x, y: size.height))
                fillPath.addLine(to: CGPoint(x: first.x, y: size.height))
                fillPath.closeSubpath()
                ctx.fill(
                    fillPath,
                    with: .linearGradient(
                        Gradient(colors: [color.opacity(0.22), color.opacity(0.01)]),
                        startPoint: CGPoint(x: 0, y: 0),
                        endPoint: CGPoint(x: 0, y: size.height)
                    )
                )
            }
            ctx.stroke(linePath, with: .color(color), style: StrokeStyle(lineWidth: 1.5, lineCap: .round, lineJoin: .round))
        }
    }
}
