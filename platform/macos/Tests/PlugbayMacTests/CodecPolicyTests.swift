import XCTest
@testable import PlugbayMenuCore

final class CodecPolicyTests: XCTestCase {
    @MainActor func testParentShutdownBeforeDelegateAttachesIsDeliveredOnce() async throws {
        let state = MenuState(preview: true)
        let message = try JSONDecoder().decode(MenuSnapshot.self, from: Data(#"{"type":"shutdown"}"#.utf8))
        state.receive(message)
        let delivered = expectation(description: "shutdown after delegate attaches")
        var deliveries = 0
        state.shutdown = { deliveries += 1; delivered.fulfill() }
        state.receive(message) // EOF can follow the explicit shutdown message.
        await fulfillment(of: [delivered], timeout: 2)
        XCTAssertEqual(deliveries, 1)
    }

    func testReconfigurationWaitsForSelectedCodecRateAndBitrate() {
        XCTAssertFalse(CodecPolicy.confirmsSelection(.lhdcV5, rate: 48000, bitrate: 600, active: .lhdcV5, rate: 48000, bitrate: 400))
        XCTAssertFalse(CodecPolicy.confirmsSelection(.ldac, rate: 96000, bitrate: 990, active: .ldac, rate: 48000, bitrate: 990))
        XCTAssertFalse(CodecPolicy.confirmsSelection(.ldac, rate: 48000, bitrate: 990, active: .lhdcV5, rate: 48000, bitrate: 990))
        XCTAssertTrue(CodecPolicy.confirmsSelection(.lhdcV5, rate: 48000, bitrate: 600, active: .lhdcV5, rate: 48000, bitrate: 600))
        XCTAssertTrue(CodecPolicy.confirmsSelection(.aptXHD, rate: 44100, bitrate: 529, active: .aptXHD, rate: 44100, bitrate: 529.2))
    }

    func testModelsOnlyNarrowAdvertisedCodecs() {
        XCTAssertEqual(CodecPolicy.supported(model: "freebuds-5i", advertised: [.ldac, .lhdcV5, .aac, .sbc]), [.system, .ldac, .aac, .sbc])
        XCTAssertEqual(CodecPolicy.supported(model: "realme-buds-air-8-pro", advertised: [.ldac, .lhdcV5, .aac, .sbc]), [.system, .lhdcV5, .aac, .sbc])
        XCTAssertEqual(CodecPolicy.supported(model: "freebuds-5i", advertised: []), [.system])
        XCTAssertEqual(CodecPolicy.supported(model: "other", advertised: [.aac]), [.system, .aac])
    }
}
