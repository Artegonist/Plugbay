import Foundation

public enum AudioCodec: String, CaseIterable, Codable, Identifiable {
    case system, ldac, lhdcV5 = "lhdc-v5", aptXHD = "aptx-hd", aac, sbc
    public var id: String { rawValue }
    public var title: String {
        switch self {
        case .system: return "macOS · звонки и микрофон"
        case .ldac: return "LDAC"
        case .lhdcV5: return "LHDC V5"
        case .aptXHD: return "aptX HD"
        case .aac: return "AAC"
        case .sbc: return "SBC"
        }
    }
    public var isHD: Bool { self == .ldac || self == .lhdcV5 || self == .aptXHD }
}

public enum CodecPolicy {
    static func confirmsSelection(_ requested: AudioCodec, rate selectedRate: Double, bitrate selectedBitrate: Int,
                                  active: AudioCodec?, rate activeRate: Double, bitrate activeBitrate: Double) -> Bool {
        requested.isHD && requested == active && selectedRate == activeRate && abs(Double(selectedBitrate) - activeBitrate) < 1
    }

    // A model allow-list only narrows live AVDTP results. A model name never proves support.
    public static func supported(model: String, advertised: [AudioCodec]) -> [AudioCodec] {
        let allowed: Set<AudioCodec>
        switch model {
        case "freebuds", "freebuds-5i": allowed = [.ldac, .aac, .sbc]
        case "realme-buds-air-8-pro": allowed = [.lhdcV5, .aac, .sbc]
        default: allowed = Set(AudioCodec.allCases.filter { $0 != .system })
        }
        return AudioCodec.allCases.filter { $0 == .system || (advertised.contains($0) && allowed.contains($0)) }
    }

    public static func bitrates(codec: AudioCodec, rate: Double, minimum: Int = 0, maximum: Int = 1000) -> [Int] {
        let rates: [Int]
        switch codec {
        case .ldac: rates = rate.truncatingRemainder(dividingBy: 44100) == 0 ? [303, 606, 909] : [330, 660, 990]
        case .lhdcV5: rates = [400, 600, 900, 1000]
        case .aptXHD: rates = [rate == 44100 ? 529 : 576]
        default: rates = []
        }
        return rates.filter { $0 >= minimum && $0 <= maximum }
    }
}
