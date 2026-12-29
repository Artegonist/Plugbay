import XCTest
@testable import PlugbayBridgeCore

final class ContractTests: XCTestCase {
    private let now = Date(timeIntervalSince1970: 1_767_000_000)
    private func link(host: String = "192.168.1.12", suffix: String = "") -> String {
        "plugbay-companion://pair?v=1&host=\(host)&port=45000&fingerprint=\(String(repeating: "a", count: 64))&code=\(String(repeating: "b", count: 64))&expires=1767000300000\(suffix)"
    }
    func testPairingRejectsOtherSchemesDuplicatesAndPublicHosts() throws {
        let target = try PairingTarget(link: link(), now: now)
        XCTAssertEqual(target.endpoint("/v1/snapshot").absoluteString, "https://192.168.1.12:45000/v1/snapshot")
        for host in ["example.com", "8.8.8.8", "192.168.1.12@evil.test", "192.168.1.012", "2130706433"] {
            XCTAssertThrowsError(try PairingTarget(link: link(host: host), now: now))
        }
        XCTAssertThrowsError(try PairingTarget(link: link(suffix: "&host=127.0.0.1"), now: now))
        XCTAssertThrowsError(try PairingTarget(link: link().replacingOccurrences(of: "plugbay-companion:", with: "https:"), now: now))
    }
    func testExpiredAndImplausiblyLongPairingCodesAreRefused() {
        XCTAssertThrowsError(try PairingTarget(link: link(), now: now.addingTimeInterval(301)))
        XCTAssertThrowsError(try PairingTarget(link: link(), now: now.addingTimeInterval(-301)))
    }
    func testSharedSnapshotPreservesMillisecondsAndActualOrigin() throws {
        let url = Bundle.module.url(forResource: "snapshot-v1", withExtension: "json", subdirectory: "Fixtures")!
        let original = try Data(contentsOf: url)
        let snapshot = try JSONDecoder().decode(BridgeSnapshot.self, from: original)
        XCTAssertEqual(snapshot.version, 1)
        XCTAssertEqual(snapshot.source.app_id, "test.synthetic.health")
        XCTAssertEqual(snapshot.source.transport, "Plugbay Companion")
        XCTAssertEqual(snapshot.days.first?.steps, 1500)
        XCTAssertEqual(snapshot.heart_rate.first?.timestamp, 1_767_000_000_000)
        let encoded = try snapshot.encoded()
        let lhs = try JSONSerialization.jsonObject(with: original) as? NSDictionary
        let rhs = try JSONSerialization.jsonObject(with: encoded) as? NSDictionary
        XCTAssertEqual(lhs, rhs)
    }
}
