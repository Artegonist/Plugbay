import AppKit
import PlugbayMenuCore
import SwiftUI

private enum Ink {
    static let background = Color(hex: 0x101318)
    static let surface = Color(hex: 0x1b2029)
    static let well = Color(hex: 0x232a34)
    static let muted = Color(hex: 0x99a6ba)
    static let blue = Color(hex: 0x88bcff)
    static let mint = Color(hex: 0x58d8cc)
}

struct MenuContent: View {
    @ObservedObject var state: MenuState
    @ObservedObject var engine: CodecEngine
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private var device: MenuDevice? { state.selected }

    var body: some View {
        VStack(spacing: 16) {
            header
            if let device {
                if state.devices.count > 1 {
                    Picker("Наушники", selection: $state.selectedID) {
                        ForEach(state.devices) { Text($0.name).tag(Optional($0.id)) }
                    }.labelsHidden().disabled(state.busy || engine.busy)
                }
                ScrollView {
                    VStack(spacing: 16) {
                        headphoneCard(device)
                        controls(device)
                        if let codec = device.codec { headsetCodec(device, info: codec) }
                        if let bindings = device.tap_bindings, !bindings.isEmpty { taps(device, bindings: bindings) }
                        codecCard
                    }
                }.frame(maxHeight: 650)
            } else {
                VStack(spacing: 14) {
                    Image(systemName: "headphones.circle").font(.system(size: 52, weight: .ultraLight)).foregroundStyle(Ink.blue)
                    Text("Ваш звук — под рукой").font(.headline)
                    Text("Подключите наушники в Plugbay, чтобы видеть заряд и менять режимы.")
                        .foregroundStyle(Ink.muted).multilineTextAlignment(.center)
                    Button("Найти устройства") { state.send("scan") }.buttonStyle(.borderedProminent)
                }.padding(.vertical, 26)
            }
            if let message = state.error ?? engine.message {
                Text(message).font(.system(size: 11)).foregroundStyle(Ink.muted)
                    .frame(maxWidth: .infinity, alignment: .leading).fixedSize(horizontal: false, vertical: true)
            }
            footer
        }
        .padding(20).frame(width: 368)
        .font(.system(size: 12)).foregroundStyle(Color(hex: 0xf3f6fc))
        .background(Ink.background)
        .preferredColorScheme(.dark)
        .animation(reduceMotion ? nil : .easeOut(duration: 0.16), value: device?.anc)
    }

    private var header: some View {
        HStack(alignment: .center) {
            HStack(spacing: 7) {
                Image(systemName: "waveform.path").font(.system(size: 20, weight: .bold)).foregroundStyle(Ink.mint)
                Text("Plugbay").font(.system(size: 19, weight: .semibold, design: .rounded))
            }
            Spacer()
            if state.busy || engine.busy { ProgressView().controlSize(.mini) }
            Text(state.demo ? "ЭМУЛЯТОР" : "АУДИО")
                .font(.system(size: 9, weight: .semibold, design: .monospaced)).tracking(1.5)
                .foregroundStyle(Ink.muted)
        }
    }

    private func headphoneCard(_ device: MenuDevice) -> some View {
        VStack(spacing: 14) {
            HStack(alignment: .top) {
                VStack(alignment: .leading, spacing: 6) {
                    Text(device.name).font(.system(size: 16, weight: .semibold)).lineLimit(2)
                    HStack(spacing: 5) {
                        Circle().fill(device.connected || engine.phase == .streaming ? Color(hex: 0x6bdd94) : Ink.muted).frame(width: 5, height: 5)
                        Text(device.connected ? "Подключено" : engine.phase == .streaming ? "HD-аудио подключено" : "Управление отключено")
                            .font(.system(size: 10)).foregroundStyle(Ink.muted)
                    }
                }
                Spacer(minLength: 8)
                Image(systemName: "earbuds").font(.system(size: 45, weight: .light))
                    .foregroundStyle(LinearGradient(colors: [.white, Ink.blue], startPoint: .topLeading, endPoint: .bottomTrailing))
                    .shadow(color: Ink.blue.opacity(0.3), radius: 16, y: 6).accessibilityHidden(true)
            }
            HStack(spacing: 8) {
                battery("L", symbol: "earbud.left", level: device.battery.left, status: device.battery.status.left)
                battery("R", symbol: "earbud.right", level: device.battery.right, status: device.battery.status.right)
                battery("КЕЙС", symbol: "earbuds.case", level: device.battery.case, status: device.battery.status.case)
            }
            if !device.connected && !engine.busy {
                Button("Подключить управление") { state.send("connect") }
                    .buttonStyle(.bordered).disabled(state.busy)
            }
        }
        .padding(16).background(
            LinearGradient(colors: [Color(hex: 0x283749), Ink.surface], startPoint: .topLeading, endPoint: .bottomTrailing),
            in: RoundedRectangle(cornerRadius: 18))
        .overlay(RoundedRectangle(cornerRadius: 18).strokeBorder(.white.opacity(0.07)))
    }

    private func battery(_ label: String, symbol: String, level: Int?, status: BatteryCell) -> some View {
        let stale = status.stale || status.active == false
        return VStack(alignment: .leading, spacing: 9) {
            HStack(spacing: 4) {
                Image(systemName: symbol)
                Text(label).font(.system(size: 9, weight: .medium, design: .monospaced))
                Spacer(minLength: 0)
                if status.charging == true { Image(systemName: "bolt.fill").foregroundStyle(Ink.mint) }
            }.foregroundStyle(Ink.muted).font(.system(size: 11))
            Text(level.map { "\($0)%" } ?? "—")
                .font(.system(size: 21, weight: .medium, design: .rounded)).monospacedDigit()
                .foregroundStyle(stale ? Ink.muted : .white)
            GeometryReader { geo in
                Capsule().fill(.white.opacity(0.1)).overlay(alignment: .leading) {
                    Capsule().fill(stale ? Ink.muted : (level ?? 0) <= 20 ? Color(hex: 0xff827d) : Ink.mint)
                        .frame(width: geo.size.width * CGFloat(level ?? 0) / 100)
                }
            }.frame(height: 3)
            if stale { Text("сохранён").font(.system(size: 8)).foregroundStyle(Ink.muted) }
        }.padding(10).frame(maxWidth: .infinity, alignment: .leading)
            .background(.black.opacity(0.15), in: RoundedRectangle(cornerRadius: 11))
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("\(label): \(level.map { "\($0) процентов" } ?? "нет данных")\(stale ? ", сохранённое значение" : "")\(status.charging == true ? ", заряжается" : "")")
    }

    private func controls(_ device: MenuDevice) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            eyebrow("ВАШЕ ПРОСТРАНСТВО")
            HStack(spacing: 7) {
                ForEach(NoiseMode.allCases, id: \.self) { mode in
                    Button { state.send("anc", mode: mode) } label: {
                        VStack(spacing: 8) {
                            Image(systemName: mode.symbol).font(.system(size: 18, weight: .medium))
                            Text(mode.title).font(.system(size: 10, weight: .medium))
                        }.frame(maxWidth: .infinity).frame(height: 65)
                            .foregroundStyle(device.anc == mode ? Ink.blue : Ink.muted)
                            .background(device.anc == mode ? Ink.blue.opacity(0.13) : Ink.surface, in: RoundedRectangle(cornerRadius: 12))
                            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(device.anc == mode ? Ink.blue.opacity(0.4) : .white.opacity(0.04)))
                    }.buttonStyle(.plain).disabled(state.busy || engine.busy || !device.supports(mode))
                        .accessibilityLabel(mode.title).accessibilityAddTraits(device.anc == mode ? .isSelected : [])
                }
            }
            HStack {
                Label("Игровой режим", systemImage: "bolt.horizontal.circle")
                Spacer()
                Toggle("Игровой режим", isOn: Binding(get: { device.latency ?? false }, set: { state.send("game", enabled: $0) }))
                    .labelsHidden().toggleStyle(.switch).controlSize(.mini).tint(Ink.mint)
            }
                .disabled(state.busy || engine.busy || !device.connected || !device.capabilities.low_latency)
                .padding(12).background(Ink.surface, in: RoundedRectangle(cornerRadius: 11))
        }
    }

    private var codecCard: some View {
        VStack(alignment: .leading, spacing: 11) {
            HStack {
                eyebrow("HD-АУДИО macOS")
                Spacer()
                Text(engine.active?.title ?? (engine.phase == .system ? "macOS" : "A2DP…")).font(.system(size: 10, weight: .bold, design: .monospaced))
                    .foregroundStyle(Ink.mint).padding(.horizontal, 7).padding(.vertical, 4)
                    .background(Ink.mint.opacity(0.1), in: Capsule())
            }
            Picker("Кодек", selection: Binding(get: { engine.requested }, set: { state.choose($0) })) {
                ForEach(engine.available) { codec in
                    Text(codec.isHD || codec == .system ? codec.title : "\(codec.title) · macOS").tag(codec)
                        .disabled(codec == .aac || codec == .sbc)
                }
            }.disabled(state.demo || state.busy || engine.busy)
            if engine.active != nil || engine.requested.isHD {
                HStack(spacing: 12) {
                    Picker("Частота", selection: Binding(get: { engine.selectedRate }, set: { engine.choose(engine.requested, bitrate: engine.selectedBitrate, sampleRate: $0) })) {
                        ForEach(engine.sampleRates, id: \.self) { Text(String(format: "%g кГц", $0 / 1000)).tag($0) }
                    }
                    Picker("Битрейт", selection: Binding(get: { engine.selectedBitrate }, set: { engine.choose(engine.requested, bitrate: $0, sampleRate: engine.selectedRate) })) {
                        ForEach(engine.presets, id: \.self) { Text("\($0) кбит/с").tag($0) }
                    }
                }.labelsHidden().disabled(engine.busy)
            }
            HStack(spacing: 6) {
                Image(systemName: engine.active == nil ? "mic.fill" : "waveform.path")
                Text(audioStatus)
            }.font(.system(size: 10)).foregroundStyle(Ink.muted).monospacedDigit()
            if !state.demo && !engine.audioDriverReady {
                Text(engine.audioDriverInstalled ? "Драйвер установлен. Перезагрузите Mac для загрузки CoreAudio." : "Для LHDC V5 установите аудиодрайвер и перезагрузите Mac.")
                    .font(.system(size: 10)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                if !engine.audioDriverInstalled {
                    Button("Скопировать команду установки драйвера") {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(CodecEngine.installDriverCommand, forType: .string)
                    }.buttonStyle(.link).font(.system(size: 11))
                }
            }
            if engine.available == [.system] {
                Button("Проверить A2DP-кодеки…") { state.probe() }
                    .buttonStyle(.link).font(.system(size: 11)).foregroundStyle(Ink.blue)
                    .disabled(state.demo || state.busy || engine.busy || device == nil)
                    .help("Ненадолго переподключает наушники, читает возможности и возвращает их macOS. Звук не захватывается.")
            }
            if engine.active != nil {
                Button { engine.stop() } label: { Label("Вернуть macOS для звонка", systemImage: "phone.arrow.up.right") }
                    .buttonStyle(.bordered).controlSize(.small)
            }
        }.padding(14).background(Ink.surface, in: RoundedRectangle(cornerRadius: 14))
    }

    private func headsetCodec(_ device: MenuDevice, info: HeadsetCodecInfo) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            eyebrow("КОДЕК НАУШНИКОВ")
            Picker("Кодек наушников", selection: Binding(get: { info.current }, set: { state.send("codec", codec: $0) })) {
                ForEach(HeadsetCodec.allCases.filter { info.available.contains($0) }) { codec in
                    Text(codec.title).tag(codec)
                }
            }.pickerStyle(.segmented)
                .disabled(state.busy || engine.ownsAudio || !device.connected || device.capabilities.codec != true)
            Text("При смене профиля наушники могут ненадолго переподключиться; управление восстановится автоматически. Для потока LHDC V5 включите HD-аудио ниже.")
                .font(.system(size: 10)).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
        }.padding(14).background(Ink.surface, in: RoundedRectangle(cornerRadius: 14))
    }

    private func taps(_ device: MenuDevice, bindings: [MenuTapBinding]) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            eyebrow("ЖЕСТЫ НАУШНИКОВ")
            ForEach(bindings) { binding in
                Picker("\(binding.side.title) · \(binding.gesture.title)", selection: Binding(get: { binding.action }, set: {
                    state.send("tap", binding: MenuTapBinding(side: binding.side, gesture: binding.gesture, action: $0))
                })) {
                    ForEach(binding.gesture.actions, id: \.self) { Text($0.title).tag($0) }
                }
            }
        }.padding(14).background(Ink.surface, in: RoundedRectangle(cornerRadius: 14))
            .disabled(state.busy || engine.busy || !device.connected || device.capabilities.tap_bindings != true)
    }

    private var footer: some View {
        HStack {
            Button { state.send("open") } label: { Label("Открыть Plugbay", systemImage: "arrow.up.right.square") }
                .buttonStyle(.plain).foregroundStyle(Ink.blue)
            Spacer()
            Button { state.send("refresh") } label: { Image(systemName: "arrow.clockwise") }
                .buttonStyle(.plain).help("Обновить заряд").disabled(state.busy || engine.busy)
            Button { NSApp.terminate(nil) } label: { Image(systemName: "xmark.circle") }
                .buttonStyle(.plain).help("Закрыть Menu Bar и вернуть звук macOS")
        }.font(.system(size: 11)).foregroundStyle(Ink.muted)
    }
    private var audioStatus: String {
        if let active = engine.active {
            return String(format: "Активно: %@ · %g кГц · %.0f кбит/с", active.title, engine.rate / 1000, engine.kbps)
        }
        switch engine.phase {
        case .system: return "Системный профиль · микрофон доступен"
        case .probing: return "Читаем возможности наушников…"
        case .starting: return "Согласуем HD-подключение…"
        case .stopping: return "Возвращаем системный аудиопрофиль…"
        case .streaming: return "Ожидаем подтверждение формата…"
        }
    }
    private func eyebrow(_ label: String) -> some View {
        Text(label).font(.system(size: 9, weight: .medium, design: .monospaced)).tracking(1.3).foregroundStyle(Ink.muted)
    }
}

private extension Color {
    init(hex: UInt32) {
        self.init(red: Double((hex >> 16) & 255) / 255, green: Double((hex >> 8) & 255) / 255, blue: Double(hex & 255) / 255)
    }
}
