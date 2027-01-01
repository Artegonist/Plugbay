import XCTest
import BlueBloom
import LHDCV5
import LDAC
@testable import PlugbayMenuCore

final class EncoderTests: XCTestCase {
    func testLHDCNegotiatesOnlyValidRatesVersionsDepthAndLimits() throws {
        let codec = try XCTUnwrap(A2DPCodec.codec(id: .lhdcV5))
        let caps = codec.fullCapabilityElement
        XCTAssertEqual(Array(caps.prefix(8)), [0, 255, 0x3a, 5, 0, 0, 0x35, 0x4c])
        let options = CodecOptions()
        options.presets = [.lhdcV5: 600]
        let config = try XCTUnwrap(codec.configuration(forCapability: caps, sampleRate: 48000, options: options))
        XCTAssertEqual(config.codec, .lhdcV5)
        XCTAssertEqual(config.nominalKbps, 600)
        XCTAssertEqual(config.bitsPerSample, 24)
        XCTAssertEqual([UInt8](config.element)[8], 0x10)
        XCTAssertEqual([UInt8](config.element)[10], 0x11)
        XCTAssertEqual(Array(config.element.suffix(2)), [0, 0])
        XCTAssertNil(codec.configuration(forCapability: caps, sampleRate: 32000, options: options))
        var limited = [UInt8](caps)
        limited[9] = 0x14
        let limitedConfig = try XCTUnwrap(codec.configuration(forCapability: Data(limited), sampleRate: 48000, options: options))
        XCTAssertEqual(limitedConfig.nominalKbps, 400)
        XCTAssertEqual(limitedConfig.bitsPerSample, 16)
        limited[10] = 0x10
        XCTAssertTrue(codec.sampleRates(inCapability: Data(limited)).isEmpty)
        limited[10] = 0x01
        XCTAssertTrue(codec.sampleRates(inCapability: Data(limited)).isEmpty)
        for size in 0..<13 { XCTAssertFalse(codec.matchesElement(Data(caps.prefix(size)))) }
    }

    func testC99EncoderProducesWholeFramesAtAllRequestedBitrates() throws {
        for rate in [44100, 48000, 96000, 192000] {
            for bitrate in [400, 600, 900, 1000] {
                let first = try packets(rate: rate, bitrate: bitrate)
                let second = try packets(rate: rate, bitrate: bitrate)
                XCTAssertEqual(first, second, "deterministic \(rate)/\(bitrate)")
                XCTAssertGreaterThan(first.count, 3)
            }
        }
    }

    private func packets(rate: Int, bitrate: Int) throws -> [Data] {
        var error = [CChar](repeating: 0, count: 200)
        let index: Int32 = [400: 5, 900: 7, 1000: 8][bitrate] ?? 5
        let encoder = try XCTUnwrap(lhdcv5_a2dp_open(Int32(rate), 24, index, 8, 0, 1009, &error, error.count))
        defer { lhdcv5_a2dp_close(encoder) }
        XCTAssertEqual(lhdcv5_a2dp_set_bitrate_kbps(encoder, Int32(bitrate), &error, error.count), 0)
        let frames = lhdcv5_a2dp_frames_per_call(encoder)
        XCTAssertEqual(frames, rate <= 48000 ? 240 : rate / 200)
        // Synthetic deterministic PCM; no audio file is read or produced.
        let pcm = (0..<(frames * 6)).map { UInt8(truncatingIfNeeded: ($0 * 73) ^ ($0 >> 2)) }
        var output = [UInt8](repeating: 0, count: 1009)
        var result: [Data] = []
        for _ in 0..<24 {
            var samples = 0
            let written = lhdcv5_a2dp_encode(encoder, pcm, &output, output.count, &samples, &error, error.count)
            XCTAssertGreaterThanOrEqual(written, 0, String(cString: error))
            guard written > 0 else { continue }
            XCTAssertLessThanOrEqual(Int(written), 1009)
            let count = Int(output[0] >> 2)
            XCTAssertGreaterThan(count, 0)
            XCTAssertEqual(output[0] & 3, 0)
            XCTAssertEqual(output[1], UInt8(truncatingIfNeeded: result.count))
            XCTAssertEqual(samples, frames * count)
            var offset = 2
            for _ in 0..<count {
                XCTAssertLessThan(offset + 1, Int(written))
                guard offset + 1 < Int(written) else { break }
                let header = Int(output[offset]) | Int(output[offset + 1]) << 8
                offset += 2 + 2 * (header & 0x3ff)
            }
            XCTAssertEqual(offset, Int(written), "whole LHDC frames, no fragmentation")
            result.append(Data(output.prefix(Int(written))))
        }
        return result
    }

    func testIntermediateRateCanReturnToItsNearestIndex() throws {
        let encoder = try XCTUnwrap(lhdcv5_enc_new(1))
        defer { lhdcv5_enc_free(encoder) }
        XCTAssertEqual(lhdcv5_enc_init_encoder(encoder, 48000, 24, 5, 1007, 20), 0)
        XCTAssertEqual(lhdcv5_enc_set_bitrate_kbps(encoder, 600), 0)
        XCTAssertEqual(lhdcv5_enc_set_bitrate_index(encoder, 7, true), 0)
        var bitrate: UInt32 = 0
        XCTAssertEqual(lhdcv5_enc_get_last_bitrate(encoder, &bitrate), 0)
        XCTAssertEqual(bitrate, 900)
        XCTAssertNotEqual(lhdcv5_enc_set_bitrate_kbps(encoder, 1001), 0)
        var bytes: UInt32 = 0
        XCTAssertNotEqual(lhdcv5_enc_frame_bytes(32000, 600, &bytes), 0)
        XCTAssertNotEqual(lhdcv5_enc_frame_bytes(48000, 600, nil), 0)
    }

    func testBitratesRespectEndpointLimitsAndSampleRateFamily() {
        XCTAssertEqual(CodecPolicy.bitrates(codec: .lhdcV5, rate: 48000, maximum: 500), [400])
        XCTAssertEqual(CodecPolicy.bitrates(codec: .lhdcV5, rate: 96000, minimum: 400, maximum: 900), [400, 600, 900])
        XCTAssertEqual(CodecPolicy.bitrates(codec: .ldac, rate: 44100), [303, 606, 909])
        XCTAssertEqual(CodecPolicy.bitrates(codec: .ldac, rate: 96000), [330, 660, 990])
        XCTAssertTrue(CodecPolicy.bitrates(codec: .aac, rate: 48000).isEmpty)
    }

    func testModeSwitchesRequireMatchingCompletion() {
        var requests = ControlRequests()
        let id = requests.begin()!
        XCTAssertNil(requests.begin())
        XCTAssertFalse(requests.complete(id + 1))
        XCTAssertEqual(requests.pending, id)
        XCTAssertTrue(requests.complete(id))
        XCTAssertNotEqual(requests.begin(), id)
        requests.cancel()
        XCTAssertNil(requests.pending)
    }

    @MainActor func testEngineIsInertUntilAnExplicitHDSelection() {
        let engine = CodecEngine()
        XCTAssertEqual(engine.phase, .system)
        XCTAssertFalse(engine.ownsAudio)
        engine.choose(.ldac)
        XCTAssertEqual(engine.phase, .system)
        XCTAssertNil(engine.active)
        XCTAssertEqual(engine.available, [.system])
    }
}
