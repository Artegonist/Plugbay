import Foundation

public struct BridgeSnapshot: Codable, Sendable {
    public let version: Int
    public let installation_id: String
    public let generated_at: Int64
    public let source: Source
    public let period: Period
    public let days: [DailySteps]
    public let heart_rate: [Reading]
    public let sleep_stages: [SleepStage]

    public struct Source: Codable, Sendable {
        public let platform: String
        public let app_id: String
        public let name: String
        public let transport: String
        public let time_zone: String
        public init(appID: String, name: String, transport: String, timeZone: String) {
            platform = "ios"; app_id = appID; self.name = name
            self.transport = transport; time_zone = timeZone
        }
    }
    public struct Period: Codable, Sendable {
        public let start: Int64
        public let end: Int64
        public init(start: Int64, end: Int64) { self.start = start; self.end = end }
    }
    public struct DailySteps: Codable, Sendable {
        public let date: String
        public let steps: Int
        public let measured_at: Int64
        public init(date: String, steps: Int, measuredAt: Int64) {
            self.date = date; self.steps = steps; measured_at = measuredAt
        }
    }
    public struct Reading: Codable, Sendable {
        public let timestamp: Int64
        public let value: Int
        public init(timestamp: Int64, value: Int) { self.timestamp = timestamp; self.value = value }
    }
    public struct SleepStage: Codable, Sendable {
        public let start: Int64
        public let end: Int64
        public let kind: Int
        public init(start: Int64, end: Int64, kind: Int) {
            self.start = start; self.end = end; self.kind = kind
        }
    }
    public init(installationID: String, generatedAt: Int64, source: Source, period: Period,
                days: [DailySteps], heartRate: [Reading], sleepStages: [SleepStage]) {
        version = 1; installation_id = installationID; generated_at = generatedAt
        self.source = source; self.period = period; self.days = days
        heart_rate = heartRate; sleep_stages = sleepStages
    }
    public func encoded() throws -> Data {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .prettyPrinted, .withoutEscapingSlashes]
        return try encoder.encode(self)
    }
}

public extension Date {
    var plugbayMilliseconds: Int64 { Int64((timeIntervalSince1970 * 1000).rounded(.down)) }
}
