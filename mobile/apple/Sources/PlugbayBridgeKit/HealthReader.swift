#if os(iOS)
import Foundation
import HealthKit
import PlugbayBridgeCore

struct HealthSource: Identifiable, Hashable {
    let source: HKSource
    var id: String { source.bundleIdentifier }
    var name: String { source.name }
}

@MainActor final class HealthReader {
    private let store = HKHealthStore()
    private let stepType = HKQuantityType.quantityType(forIdentifier: .stepCount)!
    private let pulseType = HKQuantityType.quantityType(forIdentifier: .heartRate)!
    private let sleepType = HKCategoryType.categoryType(forIdentifier: .sleepAnalysis)!

    func authorize() async throws {
        guard HKHealthStore.isHealthDataAvailable() else { throw BridgeError.emptyHistory }
        try await store.requestAuthorization(toShare: [], read: [stepType, pulseType, sleepType])
    }
    func sources() async throws -> [HealthSource] {
        let since = Calendar.current.date(byAdding: .day, value: -7, to: Date())!
        let predicate = HKQuery.predicateForSamples(withStart: since, end: Date())
        var sources = Set<HKSource>()
        for type in [stepType as HKSampleType, pulseType as HKSampleType, sleepType as HKSampleType] {
            let found: Set<HKSource> = try await withCheckedThrowingContinuation { continuation in
                let query = HKSourceQuery(sampleType: type, samplePredicate: predicate) { _, sources, error in
                    if let error { continuation.resume(throwing: error) }
                    else { continuation.resume(returning: sources ?? []) }
                }
                store.execute(query)
            }
            sources.formUnion(found)
        }
        return sources.map(HealthSource.init).sorted { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending }
    }
    private func samples(_ type: HKSampleType, predicate: NSPredicate, limit: Int) async throws -> [HKSample] {
        try await withCheckedThrowingContinuation { continuation in
            let query = HKSampleQuery(sampleType: type, predicate: predicate, limit: limit,
                                      sortDescriptors: [NSSortDescriptor(key: HKSampleSortIdentifierEndDate, ascending: false)]) { _, samples, error in
                if let error { continuation.resume(throwing: error) }
                else { continuation.resume(returning: samples ?? []) }
            }
            store.execute(query)
        }
    }
    func snapshot(source: HealthSource, installationID: String, transport: String) async throws -> BridgeSnapshot {
        let calendar = Calendar.current
        let end = Date()
        let start = calendar.date(byAdding: .day, value: -6, to: calendar.startOfDay(for: end))!
        let origin = HKQuery.predicateForObjects(from: source.source)
        let range = HKQuery.predicateForSamples(withStart: start, end: end)
        let predicate = NSCompoundPredicate(andPredicateWithSubpredicates: [origin, range])
        let formatter = DateFormatter(); formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.calendar = Calendar(identifier: .gregorian); formatter.timeZone = calendar.timeZone; formatter.dateFormat = "yyyy-MM-dd"
        var days: [BridgeSnapshot.DailySteps] = []
        for index in 0..<7 {
            let dayStart = calendar.date(byAdding: .day, value: index, to: start)!
            let dayEnd = min(calendar.date(byAdding: .day, value: 1, to: dayStart)!, end)
            let dayRange = HKQuery.predicateForSamples(withStart: dayStart, end: dayEnd, options: .strictStartDate)
            let dayPredicate = NSCompoundPredicate(andPredicateWithSubpredicates: [origin, dayRange])
            let total: Double? = try await withCheckedThrowingContinuation { continuation in
                let query = HKStatisticsQuery(quantityType: stepType, quantitySamplePredicate: dayPredicate, options: .cumulativeSum) { _, result, error in
                    if let error { continuation.resume(throwing: error) }
                    else { continuation.resume(returning: result?.sumQuantity()?.doubleValue(for: .count())) }
                }
                store.execute(query)
            }
            if let total, total.isFinite, total >= 0, total <= 1_000_000,
               let measured = try await samples(stepType, predicate: dayPredicate, limit: 1).first {
                let measuredAt = max(dayStart, min(measured.endDate, dayEnd.addingTimeInterval(-0.001)))
                days.append(.init(date: formatter.string(from: dayStart), steps: Int(total.rounded()), measuredAt: measuredAt.plugbayMilliseconds))
            }
        }
        let pulse = try await samples(pulseType, predicate: predicate, limit: 20_001)
        let sleep = try await samples(sleepType, predicate: predicate, limit: 10_001)
        guard pulse.count <= 20_000, sleep.count <= 10_000 else { throw BridgeError.tooManyRecords }
        let heartRate: [BridgeSnapshot.Reading] = pulse.compactMap { sample in
            guard let sample = sample as? HKQuantitySample else { return nil }
            let value = sample.quantity.doubleValue(for: HKUnit.count().unitDivided(by: .minute()))
            guard value.isFinite, (1...254).contains(value) else { return nil }
            return .init(timestamp: min(sample.endDate, end).plugbayMilliseconds, value: Int(value.rounded()))
        }
        let stages: [BridgeSnapshot.SleepStage] = sleep.compactMap { sample in
            guard let sample = sample as? HKCategorySample,
                  let kind = HKCategoryValueSleepAnalysis(rawValue: sample.value) else { return nil }
            let value: Int
            switch kind {
            case .asleepDeep: value = 1
            case .asleepCore, .asleepUnspecified: value = 2
            case .asleepREM: value = 3
            case .awake: value = 4
            default: return nil
            }
            guard sample.endDate > start, sample.startDate < end, sample.endDate > sample.startDate else { return nil }
            return .init(start: sample.startDate.plugbayMilliseconds, end: min(sample.endDate, end).plugbayMilliseconds, kind: value)
        }
        guard !days.isEmpty || !heartRate.isEmpty || !stages.isEmpty else { throw BridgeError.emptyHistory }
        return BridgeSnapshot(installationID: installationID, generatedAt: Date().plugbayMilliseconds,
                              source: .init(appID: source.id, name: source.name, transport: transport, timeZone: calendar.timeZone.identifier),
                              period: .init(start: start.plugbayMilliseconds, end: end.plugbayMilliseconds),
                              days: days, heartRate: heartRate, sleepStages: stages)
    }
}
#endif
