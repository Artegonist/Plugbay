import Foundation

public enum BridgeError: LocalizedError {
    case invalidCode, expiredCode, rejected, untrustedComputer, emptyHistory, tooManyRecords
    public var errorDescription: String? {
        switch self {
        case .invalidCode: return "Это не код подключения Plugbay. Покажите новый QR на компьютере."
        case .expiredCode: return "Код подключения истёк. Покажите новый QR на компьютере."
        case .rejected: return "Компьютер не принял запрос. Проверьте сеанс и подключитесь заново."
        case .untrustedComputer: return "Сертификат компьютера не совпадает с QR. Подключение отменено."
        case .emptyHistory: return "Нет доступных измерений. Проверьте источник и доступ в приложении Здоровье."
        case .tooManyRecords: return "В выбранном периоде слишком много измерений для экспериментального импорта."
        }
    }
}

public struct PairingTarget: Sendable {
    public let host: String
    public let port: Int
    public let fingerprint: String
    let code: String
    public let expires: Int64

    public init(link: String, now: Date = Date()) throws {
        guard link.utf8.count <= 2048, let c = URLComponents(string: link),
              c.scheme == "plugbay-companion", c.host == "pair", c.path.isEmpty,
              c.user == nil, c.password == nil, c.port == nil, c.fragment == nil,
              let items = c.queryItems, items.count == 6,
              Set(items.map(\.name)).count == 6,
              Set(items.map(\.name)) == Set(["v", "host", "port", "fingerprint", "code", "expires"])
        else { throw BridgeError.invalidCode }
        let fields = Dictionary(uniqueKeysWithValues: items.map { ($0.name, $0.value ?? "") })
        guard fields["v"] == "1", let host = fields["host"], Self.isLocalIPv4(host),
              let port = Int(fields["port"] ?? ""), (1024...65535).contains(port),
              let fingerprint = fields["fingerprint"], Self.isHex(fingerprint),
              let code = fields["code"], Self.isHex(code),
              let expires = Int64(fields["expires"] ?? "")
        else { throw BridgeError.invalidCode }
        guard expires > now.plugbayMilliseconds, expires - now.plugbayMilliseconds <= 600_000
        else { throw BridgeError.expiredCode }
        self.host = host; self.port = port; self.fingerprint = fingerprint.lowercased()
        self.code = code; self.expires = expires
    }
    private static func isHex(_ s: String) -> Bool {
        s.utf8.count == 64 && s.utf8.allSatisfy { (48...57).contains($0) || (97...102).contains($0) || (65...70).contains($0) }
    }
    private static func isLocalIPv4(_ host: String) -> Bool {
        let parts = host.split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count == 4, parts.allSatisfy({ !$0.isEmpty && $0.allSatisfy(\.isNumber) && ($0 == "0" || !$0.hasPrefix("0")) }),
              let a = UInt8(parts[0]), let b = UInt8(parts[1]), UInt8(parts[2]) != nil, UInt8(parts[3]) != nil
        else { return false }
        return a == 10 || a == 127 || (a == 172 && (16...31).contains(b)) || (a == 192 && b == 168) || (a == 169 && b == 254)
    }
    public var address: String { "\(host):\(port)" }
    public func endpoint(_ path: String) -> URL {
        var c = URLComponents(); c.scheme = "https"; c.host = host; c.port = port; c.path = path
        return c.url!
    }
}
