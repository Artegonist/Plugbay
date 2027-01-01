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
}
public struct MenuDevice: Decodable, Identifiable {
    public let id, model, name, connection: String
    public let battery: Battery
    public let anc: NoiseMode?
    public let latency: Bool?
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
