#if os(iOS)
import SwiftUI
import UniformTypeIdentifiers
import PlugbayBridgeCore

@MainActor private final class BridgeModel: ObservableObject {
    @Published var sources: [HealthSource] = []
    @Published var selected = ""
    @Published var busy = false
    @Published var message: String?
    @Published var connected: String?
    @Published var snapshot: BridgeSnapshot?
    @Published var sentAt: Date?
    private let reader = HealthReader()
    private var client: CompanionClient?
    private let transport: String
    private let installationID: String
    init(transport: String) {
        self.transport = transport
        let key = "plugbay.companion.installationID"
        if let stored = UserDefaults.standard.string(forKey: key), UUID(uuidString: stored) != nil {
            installationID = stored
        } else {
            let id = UUID().uuidString.lowercased()
            UserDefaults.standard.set(id, forKey: key); installationID = id
        }
    }
    func authorize() async {
        await operation {
            try await self.reader.authorize()
            self.sources = try await self.reader.sources()
            if !self.sources.contains(where: { $0.id == self.selected }) { self.selected = "" }
            if self.sources.isEmpty { throw BridgeError.emptyHistory }
        }
    }
    func pair(link: String) async {
        await operation {
            let target = try PairingTarget(link: link.trimmingCharacters(in: .whitespacesAndNewlines))
            let client = CompanionClient(target: target)
            try await client.pair(installationID: self.installationID, name: "iPhone · \(self.transport)")
            self.client = client; self.connected = target.address; self.sentAt = nil
            self.message = "Телефон подключён. Выберите источник и отправьте историю."
        }
    }
    func read(send: Bool) async {
        await operation {
            guard let source = self.sources.first(where: { $0.id == self.selected }) else { throw BridgeError.emptyHistory }
            let snapshot = try await self.reader.snapshot(source: source, installationID: self.installationID, transport: self.transport)
            self.snapshot = snapshot
            if send {
                guard let client = self.client else { throw BridgeError.rejected }
                let received = try await client.send(snapshot)
                self.sentAt = Date(timeIntervalSince1970: Double(received) / 1000)
                self.message = "Компьютер подтвердил сохранение истории."
            } else { self.message = "История прочитана. Можно отправить её или сохранить JSON-файл." }
        }
    }
    func disconnect() { client = nil; connected = nil; sentAt = nil; message = "Передача отключена на этом телефоне." }
    private func operation(_ action: () async throws -> Void) async {
        guard !busy else { return }
        busy = true; message = nil
        defer { busy = false }
        do { try await action() }
        catch { message = error.localizedDescription }
    }
}

/// Embeddable in FMC Companion; all measurements keep their actual HealthKit source.
@MainActor public struct PlugbayBridgeView: View {
    @StateObject private var model: BridgeModel
    @State private var scanning = false
    @State private var pairingLink = ""
    @State private var exporting = false
    @State private var document = SnapshotDocument()
    public init(transport: String = "Plugbay Companion") {
        _model = StateObject(wrappedValue: BridgeModel(transport: transport))
    }
    public var body: some View {
        NavigationStack {
            Form {
                Section {
                    Label("Экспериментально", systemImage: "flask.fill").foregroundStyle(.orange)
                    Text("История часов через Apple Health — на вашем компьютере.")
                    Text("Сначала синхронизируйте часы в их приложении и включите запись в Здоровье. Plugbay читает только выбранный ниже источник.")
                        .font(.footnote).foregroundStyle(.secondary)
                }
                Section {
                    if let computer = model.connected {
                        Label(computer, systemImage: "desktopcomputer")
                        Button("Отключить", role: .destructive) { model.disconnect() }.disabled(model.busy)
                    } else {
                        Button { scanning = true } label: { Label("Сканировать QR Plugbay", systemImage: "qrcode.viewfinder") }.disabled(model.busy)
                        DisclosureGroup("Вставить ссылку подключения") {
                            SecureField("Ссылка из Plugbay", text: $pairingLink)
                                .textInputAutocapitalization(.never).autocorrectionDisabled()
                            Button("Подключить") {
                                let link = pairingLink; pairingLink = ""
                                Task { await model.pair(link: link) }
                            }.disabled(pairingLink.isEmpty || model.busy)
                        }
                    }
                } header: { Text("Компьютер") } footer: {
                    Text("В Plugbay на Mac или Linux откройте С телефона → Подключить телефон. Оба устройства должны быть в одной локальной сети. Сеанс заканчивается при выключении приёмника.")
                }
                Section {
                    Button("Разрешить чтение и найти источники") { Task { await model.authorize() } }.disabled(model.busy)
                    if !model.sources.isEmpty {
                        Picker("Источник", selection: $model.selected) {
                            Text("Выберите источник").tag("")
                            ForEach(model.sources) { source in
                                Text("\(source.name) · \(source.id)").tag(source.id)
                            }
                        }
                    }
                } header: { Text("Источник данных") } footer: {
                    Text("Выберите приложение ваших часов. Другие приложения не примешиваются; несколько устройств одного приложения могут попасть в один источник. Пустой ответ не отличает отсутствие измерений от отказа в чтении.")
                }
                Section {
                    Button("Прочитать историю") { Task { await model.read(send: false) } }
                        .disabled(model.selected.isEmpty || model.busy)
                    Button("Отправить на компьютер") { Task { await model.read(send: true) } }
                        .disabled(model.connected == nil || model.selected.isEmpty || model.busy)
                    if let snapshot = model.snapshot {
                        LabeledContent("Источник", value: snapshot.source.name)
                        LabeledContent("Дней с показаниями шагов", value: snapshot.days.count.formatted())
                        LabeledContent("Измерений пульса", value: snapshot.heart_rate.count.formatted())
                        LabeledContent("Стадий сна", value: snapshot.sleep_stages.count.formatted())
                        Button("Сохранить JSON-файл") {
                            do { document = SnapshotDocument(data: try snapshot.encoded()); exporting = true }
                            catch { model.message = error.localizedDescription }
                        }.disabled(model.busy)
                    }
                    if let sent = model.sentAt { LabeledContent("Сохранено компьютером", value: sent.formatted(date: .abbreviated, time: .shortened)) }
                } header: { Text("Последние 7 дней") } footer: {
                    Text("Передача выполняется по кнопке, пока приложение открыто. Заряд часов и команды через Apple Health недоступны. Дни без доступных измерений не стирают прежнюю историю.")
                }
                if model.busy { Section { ProgressView("Подождите…") } }
                if let message = model.message { Section { Text(message).font(.callout).accessibilityIdentifier("bridge-status") } }
            }
            .navigationTitle("Plugbay Companion")
            .sheet(isPresented: $scanning) {
                QRScanner { value in
                    scanning = false
                    Task { await model.pair(link: value) }
                }
            }
            .fileExporter(isPresented: $exporting, document: document, contentType: .json, defaultFilename: "Plugbay-history") { result in
                if case .failure(let error) = result { model.message = error.localizedDescription }
            }
            .onOpenURL { url in
                guard url.scheme == "plugbay-companion" else { return }
                Task { await model.pair(link: url.absoluteString) }
            }
        }
    }
}

private struct SnapshotDocument: FileDocument {
    static var readableContentTypes: [UTType] { [.json] }
    var data: Data
    init(data: Data = Data()) { self.data = data }
    init(configuration: ReadConfiguration) throws { data = configuration.file.regularFileContents ?? Data() }
    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper { FileWrapper(regularFileWithContents: data) }
}
#endif
