import XCTest
@testable import PlugbayMenuCore

final class CodecPolicyTests: XCTestCase {
    @MainActor func testMissingOrUnloadedHALNeverStartsTakeover() {
        for installed in [false, true] {
            let engine = CodecEngine(driverLoaded: { false }, driverInstalled: { installed })
            XCTAssertFalse(engine.requireAudioDriver())
            engine.choose(.lhdcV5)
            XCTAssertEqual(engine.phase, .system)
            XCTAssertEqual(engine.requested, .system)
            XCTAssertFalse(engine.ownsAudio)
            XCTAssertNotNil(engine.message)
            if installed { XCTAssertTrue(engine.message?.contains("Перезагрузите") == true) }
        }
    }
    func testRealmeSnapshotExposesCodecAndTapReadbacks() throws {
        let json = #"{"type":"snapshot","devices":[{"id":"fixture","model":"realme-buds-air-8-pro","name":"realme Buds Air 8 Pro","connection":"connected","anc":"off","latency":false,"codec":{"current":"aac","available":["sbc","aac","lhdc_v5"]},"tap_bindings":[{"side":"left","gesture":"triple","action":"game_mode"}],"capabilities":{"anc":true,"low_latency":true,"codec":true,"tap_bindings":true},"battery":{"left":100,"right":100,"case":80,"status":{"left":{"stale":false},"right":{"stale":false},"case":{"stale":true}}}}]}"#
        let snapshot = try JSONDecoder().decode(MenuSnapshot.self, from: Data(json.utf8))
        let device = try XCTUnwrap(snapshot.devices?.first)
        XCTAssertEqual(device.codec?.current, .aac)
        XCTAssertEqual(device.codec?.available, [.sbc, .aac, .lhdcV5])
        XCTAssertEqual(device.tap_bindings?.first?.action, .gameMode)
        XCTAssertFalse(TapGesture.double.actions.contains(.gameMode))
        XCTAssertTrue(TapGesture.triple.actions.contains(.gameMode))
        XCTAssertEqual(device.tap_bindings?.first?.payload, ["side": "left", "gesture": "triple", "action": "game_mode"])
    }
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
