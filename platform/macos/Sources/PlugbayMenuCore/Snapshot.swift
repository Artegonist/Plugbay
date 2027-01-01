import Foundation

public struct BatteryCell: Decodable {
    public let active: Bool?
    public let charging: Bool?
    public let stale: Bool
}
public struct BatteryPresence: Decodable {
    public let left, right, `case`: BatteryCell
}
public struct Battery: Decodable {
    public let left, right, `case`: Int?
    public let status: BatteryPresence
}
public enum NoiseMode: String, CaseIterable, Decodable {
    case on, transparency, off
    public var title: String {
        switch self { case .on: return "ANC"; case .transparency: return "Прозрачность"; case .off: return "Обычный" }
    }
    public var symbol: String {
        switch self { case .on: return "waveform.slash"; case .transparency: return "ear.badge.waveform"; case .off: return "waveform" }
    }
}
public struct DeviceControls: Decodable {
    public let anc, low_latency: Bool
    public let noise_modes: [NoiseMode]?
    public let codec, tap_bindings: Bool?
}

/// Earbud TL preference, distinct from the codec negotiated by the macOS audio engine.
public enum HeadsetCodec: String, CaseIterable, Codable, Identifiable {
    case lhdcV5 = "lhdc_v5", aac, sbc
    public var id: String { rawValue }
    public var title: String { self == .lhdcV5 ? "LHDC V5" : rawValue.uppercased() }
}
public struct HeadsetCodecInfo: Decodable {
    public let current: HeadsetCodec
    public let available: [HeadsetCodec]
}
public enum TapSide: String, CaseIterable, Codable {
    case left, right
    public var title: String { self == .left ? "L" : "R" }
}
public enum TapGesture: String, CaseIterable, Codable {
    case double, triple
    public var title: String { self == .double ? "Двойной тап" : "Тройной тап" }
    public var actions: [TapAction] {
        self == .double ? [.disabled, .playPause, .voiceAssistant, .nextTrack] : [.disabled, .voiceAssistant, .previousTrack, .nextTrack, .gameMode]
    }
}
public enum TapAction: String, Codable {
    case disabled, playPause = "play_pause", voiceAssistant = "voice_assistant"
    case previousTrack = "previous_track", nextTrack = "next_track", gameMode = "game_mode"
    public var title: String {
        switch self {
        case .disabled: return "Выключено"
        case .playPause: return "Пауза / воспроизведение"
        case .voiceAssistant: return "Голосовой помощник"
        case .previousTrack: return "Предыдущий трек"
        case .nextTrack: return "Следующий трек"
        case .gameMode: return "Игровой режим"
        }
    }
}
public struct MenuTapBinding: Codable, Identifiable {
    public let side: TapSide
    public let gesture: TapGesture
    public let action: TapAction
    public var id: String { side.rawValue + "-" + gesture.rawValue }
    public init(side: TapSide, gesture: TapGesture, action: TapAction) {
        self.side = side; self.gesture = gesture; self.action = action
    }
    public var payload: [String: String] { ["side": side.rawValue, "gesture": gesture.rawValue, "action": action.rawValue] }
}
public struct MenuDevice: Decodable, Identifiable {
    public let id, model, name, connection: String
    public let battery: Battery
    public let anc: NoiseMode?
    public let latency: Bool?
    public let codec: HeadsetCodecInfo?
    public let tap_bindings: [MenuTapBinding]?
    public let capabilities: DeviceControls
    public var connected: Bool { connection == "connected" }
    public func supports(_ mode: NoiseMode) -> Bool {
        connected && capabilities.anc && (capabilities.noise_modes?.contains(mode) ?? true)
    }
}

public struct MenuSnapshot: Decodable {
    public let type: String
    public let generation: UInt64?
    public let demo: Bool?
    public let devices: [MenuDevice]?
    public let error: String?
    public let request: UInt64?
}

/// Controls wait for a correlated Rust completion and use telemetry for their selected state.
public struct ControlRequests {
    public private(set) var pending: UInt64?
    private var next: UInt64 = 0
    public init() {}
    public mutating func begin() -> UInt64? {
        guard pending == nil else { return nil }
        next &+= 1
        pending = next
        return next
    }
    @discardableResult public mutating func complete(_ request: UInt64) -> Bool {
        guard pending == request else { return false }
        pending = nil
        return true
    }
    public mutating func cancel() { pending = nil }
}
