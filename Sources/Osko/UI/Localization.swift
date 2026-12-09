import Foundation
import Observation

public enum AppLanguage: String, CaseIterable, Identifiable, Sendable {
    case english = "en"
    case simplifiedChinese = "zh-Hans"

    public static let storageKey = "osko.language"

    public var id: String { rawValue }

    public var displayName: String {
        switch self {
        case .english: return "English"
        case .simplifiedChinese: return "简体中文"
        }
    }

    public nonisolated static var current: AppLanguage {
        guard let raw = UserDefaults.standard.string(forKey: storageKey),
              let lang = AppLanguage(rawValue: raw)
        else {
            return .english
        }
        return lang
    }
}

/// Reactive application locale store backed by UserDefaults (`osko.language`).
/// Defaults to English and supports instant live switching to Simplified Chinese without restart.
@MainActor
@Observable
public final class AppLocale {
    public static let shared = AppLocale()

    public var language: AppLanguage {
        didSet {
            guard oldValue != language else { return }
            UserDefaults.standard.set(language.rawValue, forKey: AppLanguage.storageKey)
        }
    }

    private init() {
        self.language = AppLanguage.current
    }
}

/// Reactive localization helper for `@MainActor` UI and store code.
/// Reading `AppLocale.shared.language` automatically registers SwiftUI Observation tracking.
@MainActor
public func L(_ en: String, _ zh: String) -> String {
    AppLocale.shared.language == .simplifiedChinese ? zh : en
}

/// Thread-safe localization helper for detached background tasks and unit-testable pure functions.
public nonisolated func LStatic(_ en: String, _ zh: String, language: AppLanguage? = nil) -> String {
    (language ?? AppLanguage.current) == .simplifiedChinese ? zh : en
}
