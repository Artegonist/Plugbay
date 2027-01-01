import AppKit
import Combine
import Foundation

@MainActor
public final class MenuState: ObservableObject {
    @Published public private(set) var devices: [MenuDevice] = []
    @Published public private(set) var demo = false
    @Published public private(set) var error: String?
    @Published public private(set) var busy = false
    @Published public var selectedID: String? {
        didSet { if selectedID != oldValue { engine.selectDevice(selected, demo: demo) } }
    }
    public let engine = CodecEngine()
    public var selected: MenuDevice? { devices.first { $0.id == selectedID } }
    private var generation: UInt64 = 0
    private var requests = ControlRequests()
    private var completion: (() -> Void)?
    private var input: PipeInput?
    private var timeout: DispatchWorkItem?
    private var refresh: Timer?
    private var engineChanges: AnyCancellable?
    private var reconnectControls = false
    private var shutdownRequested = false
    private var shutdownDelivered = false
    public var shutdown: (() -> Void)? { didSet { deliverShutdown() } }

    public init(preview: Bool = false, previewRealme: Bool = false) {
        guard !preview else { loadPreview(realme: previewRealme); return }
        input = PipeInput { [weak self] snapshot in
            DispatchQueue.main.async { self?.receive(snapshot) }
        }
        input?.start()
        engineChanges = engine.$phase.removeDuplicates().dropFirst().receive(on: DispatchQueue.main).sink { [weak self] phase in
            guard let self else { return }
            self.publishAudioOwnership()
            guard self.reconnectControls, !self.busy, !self.demo,
                  phase == .system || phase == .streaming else { return }
            self.reconnectControls = false
            self.send("connect")
        }
        refresh = Timer.scheduledTimer(withTimeInterval: 30, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, !self.busy, self.selected?.connected == true, !self.engine.busy else { return }
                self.send("refresh")
            }
        }
    }

    func receive(_ snapshot: MenuSnapshot) {
        switch snapshot.type {
        case "shutdown":
            shutdownRequested = true
            deliverShutdown()
        case "result":
            guard let request = snapshot.request, requests.complete(request) else { return }
            timeout?.cancel()
            busy = false
            error = snapshot.error
            let callback = completion
            completion = nil
            if snapshot.error == nil { callback?() }
        case "snapshot":
            if let next = snapshot.generation, next != generation {
                requests.cancel(); busy = false; completion = nil
                engine.stop()
                generation = next
            }
            let nextDemo = snapshot.demo ?? false
            if nextDemo != demo { engine.stop() }
            demo = nextDemo
            devices = snapshot.devices ?? []
            if !devices.contains(where: { $0.id == selectedID }) {
                selectedID = devices.first(where: \.connected)?.id ?? devices.first?.id
            }
            engine.selectDevice(selected, demo: demo)
        default: break
        }
    }

    private func deliverShutdown() {
        guard shutdownRequested, !shutdownDelivered, shutdown != nil else { return }
        shutdownDelivered = true
        DispatchQueue.main.async { self.shutdown?() }
    }

    public func send(_ action: String, mode: NoiseMode? = nil, enabled: Bool? = nil, codec: HeadsetCodec? = nil, binding: MenuTapBinding? = nil, completion: (() -> Void)? = nil) {
        if codec == .lhdcV5, selected?.codec?.current != .lhdcV5, !demo {
            error = nil
            guard engine.requireAudioDriver() else { return }
        }
        guard let request = requests.begin() else { return }
        self.completion = completion
        busy = true; error = nil
        var payload: [String: Any] = ["request": request, "generation": generation, "action": action]
        if let selectedID { payload["device"] = selectedID }
        if let mode { payload["mode"] = mode.rawValue }
        if let enabled { payload["enabled"] = enabled }
        if let codec { payload["codec"] = codec.rawValue }
        if let binding { payload["binding"] = binding.payload }
        guard let data = try? JSONSerialization.data(withJSONObject: payload) else { return }
        do {
            try FileHandle.standardOutput.write(contentsOf: data + Data([10]))
        } catch {
            _ = requests.complete(request); busy = false; self.error = error.localizedDescription
        }
        let task = DispatchWorkItem { [weak self] in
            MainActor.assumeIsolated {
                guard let self, self.requests.complete(request) else { return }
                self.busy = false; self.completion = nil
                self.error = "Ответ устройства ещё не получен. Проверьте подключение."
            }
        }
        timeout = task
        DispatchQueue.main.asyncAfter(deadline: .now() + 40, execute: task)
    }

    /// Release only the Rust RFCOMM session before a takeover; the A2DP stack then owns its link.
    public func probe() {
        guard !demo, !busy, !engine.ownsAudio, engine.requireAudioDriver() else { return }
        send("release") { [weak self] in
            guard let self else { return }
            self.reconnectControls = true
            self.engine.probe()
            self.publishAudioOwnership()
            if !self.engine.ownsAudio {
                self.reconnectControls = false
                self.send("connect")
            }
        }
    }

    public func choose(_ codec: AudioCodec) {
        if !codec.isHD { engine.stop(); return }
        guard !demo else { return }
        guard engine.requireAudioDriver() else { return }
        if engine.ownsAudio { engine.choose(codec); return }
        send("release") { [weak self] in
            guard let self else { return }
            self.reconnectControls = true
            self.engine.choose(codec)
            self.publishAudioOwnership()
            if !self.engine.ownsAudio {
                self.reconnectControls = false
                self.send("connect")
            }
        }
    }

    private func publishAudioOwnership() {
        let payload: [String: Any] = ["request": 0, "generation": generation, "action": "audio_owner", "enabled": engine.ownsAudio]
        if let data = try? JSONSerialization.data(withJSONObject: payload) {
            try? FileHandle.standardOutput.write(contentsOf: data + Data([10]))
        }
    }

    private func loadPreview(realme: Bool) {
        let json = #"{"type":"snapshot","generation":0,"demo":true,"devices":[{"id":"preview","model":"freebuds","name":"HUAWEI FreeBuds 5i","connection":"connected","anc":"on","latency":false,"capabilities":{"anc":true,"low_latency":true,"noise_modes":["on","off","transparency"]},"battery":{"left":82,"right":79,"case":64,"status":{"left":{"active":true,"charging":false,"stale":false},"right":{"active":true,"charging":false,"stale":false},"case":{"active":true,"charging":true,"stale":false}}}}]}"#
        var data = Data(json.utf8)
        if realme, var object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
           var devices = object["devices"] as? [[String: Any]], !devices.isEmpty {
            devices[0]["model"] = "realme-buds-air-8-pro"
            devices[0]["name"] = "realme Buds Air8 Pro"
            devices[0]["codec"] = ["current": "aac", "available": ["sbc", "aac", "lhdc_v5"]]
            devices[0]["capabilities"] = ["anc": true, "low_latency": true, "codec": true, "tap_bindings": true]
            devices[0]["tap_bindings"] = ["left", "right"].flatMap { side in
                ["double", "triple"].map { gesture in
                    ["side": side, "gesture": gesture, "action": gesture == "double" ? "play_pause" : "next_track"]
                }
            }
            object["devices"] = devices
            data = (try? JSONSerialization.data(withJSONObject: object)) ?? data
        }
        if let snapshot = try? JSONDecoder().decode(MenuSnapshot.self, from: data) { receive(snapshot) }
    }
}

private final class PipeInput: @unchecked Sendable {
    private let receive: (MenuSnapshot) -> Void
    init(receive: @escaping (MenuSnapshot) -> Void) { self.receive = receive }
    func start() {
        DispatchQueue.global(qos: .utility).async { [self] in
            var buffer = Data()
            while true {
                let chunk = FileHandle.standardInput.availableData
                if chunk.isEmpty { break }
                buffer.append(chunk)
                while let end = buffer.firstIndex(of: 10) {
                    let line = buffer[..<end]
                    if line.count <= 262144, let snapshot = try? JSONDecoder().decode(MenuSnapshot.self, from: line) {
                        receive(snapshot)
                    }
                    buffer.removeSubrange(...end)
                }
                if buffer.count > 262144 { break }
            }
            if let end = try? JSONDecoder().decode(MenuSnapshot.self, from: Data(#"{"type":"shutdown"}"#.utf8)) { receive(end) }
        }
    }
}
