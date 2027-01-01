import AppKit
import BlueBloom
import Combine
import Foundation
import IOBluetooth
import LHDCV5

@MainActor
public final class CodecEngine: ObservableObject {
    public enum Phase: Equatable { case system, probing, starting, streaming, stopping }
    @Published public private(set) var phase: Phase = .system
    @Published public private(set) var available: [AudioCodec] = [.system]
    @Published public private(set) var requested: AudioCodec = .system
    @Published public private(set) var active: AudioCodec?
    @Published public private(set) var rate: Double = 0
    @Published public private(set) var kbps: Double = 0
    @Published public private(set) var message: String?
    @Published public private(set) var presets: [Int] = []
    @Published public private(set) var sampleRates: [Double] = []
    @Published public private(set) var selectedBitrate = 400
    @Published public private(set) var selectedRate: Double = 48000
    public var busy: Bool { phase == .probing || phase == .starting || phase == .stopping }
    public var ownsAudio: Bool { controller != nil || probeSource != nil || phase == .starting || phase == .stopping }
    private var controller: StreamController?
    private var probeSource: A2DPSource?
    private var remote: [RemoteCodec] = []
    private var deviceID: String?
    private var model = ""
    private var oldOutput: String?
    private var oldInput: String?
    private var guardedInput: String?
    private var capturedRunningInput = false
    private var epoch = 0
    private var ticker: Timer?
    private var timeout: DispatchWorkItem?
    private var stoppingCompletions: [() -> Void] = []
    private let microphone = MicrophoneWatcher()
    private let driverLoaded: () -> Bool
    private let driverInstalled: () -> Bool
    public var audioDriverReady: Bool { driverLoaded() }
    public var audioDriverInstalled: Bool { driverInstalled() }
    public static let installDriverCommand = "sudo sh \"/Applications/Plugbay.app/Contents/Resources/install-audio-driver.sh\" \"/Applications/Plugbay.app\""

    public convenience init() {
        self.init(driverLoaded: { AudioOutput.driverLoaded }, driverInstalled: {
            FileManager.default.fileExists(atPath: "/Library/Audio/Plug-Ins/HAL/PlugbayAudio.driver")
        })
    }

    init(driverLoaded: @escaping () -> Bool, driverInstalled: @escaping () -> Bool) {
        self.driverLoaded = driverLoaded
        self.driverInstalled = driverInstalled
        // stdout is reserved for the parent protocol. The engine log stays on stderr.
        BBLogSetSink { line in
            if let data = (line + "\n").data(using: .utf8) { try? FileHandle.standardError.write(contentsOf: data) }
        }
        microphone.changeHandler = { [weak self] inUse in
            guard inUse, let self, self.phase == .streaming || self.phase == .starting else { return }
            self.message = "Микрофон используется — возвращаем звук macOS"
            self.stop()
        }
    }

    public func selectDevice(_ device: MenuDevice?, demo: Bool) {
        let identity = demo ? nil : device?.id
        guard identity != deviceID else { return }
        stop { [weak self] in
            guard let self else { return }
            self.deviceID = identity
            self.model = device?.model ?? ""
            self.remote = []
            self.available = [.system]
            self.message = nil
        }
    }

    /// A user-requested, read-only AVDTP capability query. Never captures or streams PCM.
    public func probe() {
        guard phase == .system, let deviceID, let device = IOBluetoothDevice(addressString: deviceID), device.isPaired() else { return }
        epoch += 1
        let current = epoch
        phase = .probing
        message = "Проверяем A2DP — подключение ненадолго прервётся"
        let source = A2DPSource(device: device, mode: .probe, rate: 48000, file: nil, seconds: 0, systemAudio: false)
        probeSource = source
        source.terminationHandler = { [weak self, weak source] code in
            MainActor.assumeIsolated {
                guard let self, let source, self.probeSource === source else { return }
                if self.phase == .stopping { self.finishedStop(); return }
                guard self.epoch == current else { return }
                self.timeout?.cancel()
                self.remote = source.remoteCodecs ?? []
                self.available = CodecPolicy.supported(model: self.model, advertised: self.remote.compactMap { $0.codec.flatMap { AudioCodec(rawValue: $0.rawValue) } })
                self.probeSource = nil
                self.phase = .system
                self.message = code == 0 ? "Возможности подтверждены через AVDTP" : "Не удалось прочитать A2DP. Проверьте Bluetooth и повторите."
            }
        }
        armTimeout(epoch: current)
        source.start()
    }

    public func choose(_ codec: AudioCodec, bitrate: Int? = nil, sampleRate: Double? = nil) {
        if codec == .system || !codec.isHD { stop(); return }
        guard requireAudioDriver() else { return }
        guard !busy, available.contains(codec), let deviceID,
              let device = IOBluetoothDevice(addressString: deviceID), device.isPaired() else { return }
        let caps = remote.filter { $0.codec?.rawValue == codec.rawValue }
        sampleRates = Array(Set(caps.flatMap { $0.sampleRates }.map { $0.doubleValue })).sorted().filter { $0 <= 96000 }
        guard !sampleRates.isEmpty else { return }
        selectedRate = sampleRate.flatMap { sampleRates.contains($0) ? $0 : nil } ?? (sampleRates.contains(48000) ? 48000 : sampleRates[0])
        var maximum = 1000, minimum = 0
        if codec == .lhdcV5 {
            // Union across valid endpoints; the engine rechecks the chosen endpoint at negotiation.
            maximum = caps.map { cap -> Int in
                guard cap.element.count >= 13 else { return 0 }
                let format = [UInt8](cap.element)[9]
                return [0: 1000, 0x10: 400, 0x20: 500, 0x30: 900][Int(format & 0x30)] ?? 0
            }.max() ?? 0
            minimum = caps.map { cap -> Int in
                guard cap.element.count >= 13 else { return 1001 }
                return [0: 64, 0x40: 160, 0x80: 256, 0xc0: 400][Int([UInt8](cap.element)[9] & 0xc0)] ?? 1001
            }.min() ?? 1001
        }
        presets = CodecPolicy.bitrates(codec: codec, rate: selectedRate, minimum: minimum, maximum: maximum)
        guard let first = presets.first else { message = "Нет совместимого битрейта"; return }
        selectedBitrate = bitrate.flatMap { presets.contains($0) ? $0 : nil } ?? first
        requested = codec
        if let controller {
            phase = .starting
            active = nil
            controller.desiredSampleRate = selectedRate
            controller.updateOptions(options())
            armTimeout(epoch: epoch)
            readStats() // Encoder-only changes do not emit a new link-status event.
            return
        }
        // Check actual HAL publication before StreamController can seize A2DP.
        // An installed but unloaded (or incompatible) bundle is not sufficient.
        epoch += 1
        let current = epoch
        phase = .starting
        VirtualDeviceKeepAlive.start()
        let published = VirtualDeviceKeepAlive.wait(forDevice: 2)
        guard epoch == current, phase == .starting else { return }
        guard published else {
            VirtualDeviceKeepAlive.stop()
            message = "CoreAudio не опубликовал Plugbay Audio. Перезагрузите Mac; Bluetooth-соединение сохранено."
            requested = .system
            phase = .system
            return
        }
        oldOutput = AudioOutput.defaultOutput.flatMap(AudioOutput.uid(of:))
        oldInput = AudioOutput.defaultInput.flatMap(AudioOutput.uid(of:))
        guardedInput = nil
        capturedRunningInput = false
        phase = .starting
        message = "Согласуем \(codec.title)…"
        let stream = StreamController(device: device, virtualDevice: true)
        controller = stream
        stream.desiredSampleRate = selectedRate
        stream.optionsProvider = { [weak self] in MainActor.assumeIsolated { self?.options() ?? CodecOptions() } }
        stream.capabilitiesHandler = { [weak self] codecs in
            MainActor.assumeIsolated {
                guard let self, self.epoch == current else { return false }
                self.remote = codecs
                self.available = CodecPolicy.supported(model: self.model, advertised: codecs.compactMap { $0.codec.flatMap { AudioCodec(rawValue: $0.rawValue) } })
                return self.available.contains(self.requested)
            }
        }
        stream.statusHandler = { [weak self] status, _, _ in
            MainActor.assumeIsolated {
                guard let self, self.epoch == current, self.phase != .stopping else { return }
                switch status {
                case .streaming, .idle:
                    self.readStats()
                case .failed, .busy, .system, .waitingHeadset:
                    self.message = "HD-подключение недоступно. Возврат к macOS."
                    self.stop()
                default: break
                }
            }
        }
        ticker = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.readStats() }
        }
        microphone.start()
        armTimeout(epoch: current)
        stream.connectNow()
    }

    @discardableResult public func requireAudioDriver() -> Bool {
        guard !driverLoaded() else { return true }
        message = driverInstalled()
            ? "Драйвер Plugbay установлен, но не загружен CoreAudio. Перезагрузите Mac перед выбором LHDC V5. Bluetooth-соединение сохранено."
            : "Для HD-аудио установите драйвер Plugbay и перезагрузите Mac. Bluetooth-соединение сохранено."
        return false
    }

    private func options() -> CodecOptions {
        let result = CodecOptions()
        let id = CodecID(rawValue: requested.rawValue)
        result.priority = [id] // Never silently replace the user's HD selection with a different codec.
        result.preferredCodec = id
        result.deviceAddress = deviceID
        let preset: Int
        switch requested {
        case .ldac: preset = presets.firstIndex(of: selectedBitrate).map { 2 - $0 } ?? 2
        case .lhdcV5: preset = [400: 5, 900: 7, 1000: 8][selectedBitrate] ?? selectedBitrate
        default: preset = 0
        }
        result.presets = [id: NSNumber(value: preset)]
        result.maxKbps = [id: NSNumber(value: selectedBitrate)]
        result.maxSampleRate = selectedRate
        return result
    }

    private func readStats() {
        guard let controller, phase == .starting || phase == .streaming,
              controller.status == .streaming || controller.status == .idle,
              let config = controller.configuration else { return }
        if phase == .starting {
            // Ignore the old configuration while an asynchronous reconfiguration is in flight.
            guard CodecPolicy.confirmsSelection(requested, rate: selectedRate, bitrate: selectedBitrate,
                active: AudioCodec(rawValue: config.codec.rawValue), rate: config.sampleRate, bitrate: config.nominalKbps) else { return }
            timeout?.cancel()
            active = AudioCodec(rawValue: config.codec.rawValue)
            if !capturedRunningInput {
                guardedInput = AudioOutput.defaultInput.flatMap(AudioOutput.uid(of:))
                capturedRunningInput = true
            }
            phase = .streaming
            AudioOutput.switchToBlueBloom()
            guard AudioOutput.isBlueBloomDefault else {
                message = "Не удалось переключить выход на Plugbay Audio"
                stop(); return
            }
        }
        message = controller.status == .idle ? "Готово к воспроизведению" : nil
        kbps = controller.recentKbps > 0 ? controller.recentKbps : controller.configuration?.nominalKbps ?? 0
        rate = config.sampleRate
    }

    private func armTimeout(epoch current: Int) {
        timeout?.cancel()
        let task = DispatchWorkItem { [weak self] in
            MainActor.assumeIsolated {
                guard let self, self.epoch == current, self.phase != .streaming else { return }
                self.message = "Истекло время ожидания A2DP. Возврат к macOS."
                self.stop()
            }
        }
        timeout = task
        DispatchQueue.main.asyncAfter(deadline: .now() + 35, execute: task)
    }

    public func stop(completion: @escaping () -> Void = {}) {
        if phase == .stopping { stoppingCompletions.append(completion); return }
        epoch += 1
        timeout?.cancel()
        ticker?.invalidate(); ticker = nil
        microphone.stop()
        active = nil; rate = 0; kbps = 0
        requested = .system
        if let probeSource {
            phase = .stopping
            stoppingCompletions.append(completion)
            _ = probeSource.handToSystem(withReason: "Plugbay: cancel probe and return to macOS")
            return
        }
        guard let controller else { finishedStop(); completion(); return }
        phase = .stopping
        stoppingCompletions.append(completion)
        _ = controller.handToSystem(withReason: "Plugbay: return to macOS for native audio and calls")
        controller.stop { [weak self] in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.controller = nil
                self.restoreOutput(tries: 80)
            }
        }
    }

    private func restoreOutput(tries: Int) {
        var waitingForInput = false
        if let oldInput, let guardedInput,
           AudioOutput.defaultInput.flatMap(AudioOutput.uid(of:)) == guardedInput {
            if let input = AudioOutput.device(uid: oldInput) {
                _ = AudioOutput.setDefaultInput(input)
            } else { waitingForInput = true }
        }
        // Do not override an output the user selected while HD was running.
        guard AudioOutput.isBlueBloomDefault else {
            if waitingForInput && tries > 0 {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { [weak self] in self?.restoreOutput(tries: tries - 1) }
            } else { finishedStop() }
            return
        }
        if let oldOutput, let device = AudioOutput.device(uid: oldOutput), AudioOutput.outputStreamCount(device) > 0 {
            _ = AudioOutput.setDefaultOutput(device)
            if waitingForInput && tries > 0 {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { [weak self] in self?.restoreOutput(tries: tries - 1) }
            } else { finishedStop() }
            return
        }
        guard tries > 0 else {
            _ = AudioOutput.restorePrevious()
            message = "macOS ещё не опубликовала наушники. Выберите их в настройках звука."
            finishedStop(); return
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { [weak self] in self?.restoreOutput(tries: tries - 1) }
    }

    private func finishedStop() {
        probeSource = nil
        VirtualDeviceKeepAlive.stop()
        phase = .system
        let completions = stoppingCompletions
        stoppingCompletions = []
        completions.forEach { $0() }
    }
}
