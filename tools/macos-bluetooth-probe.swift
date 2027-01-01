// Read public Bluetooth discovery/SDP metadata; never opens a control or audio channel.
// swift tools/macos-bluetooth-probe.swift [--inquiry] [--address AA:BB:CC:DD:EE:FF]
import Foundation
import IOBluetooth

final class Probe: NSObject, IOBluetoothDeviceInquiryDelegate {
    var complete = false
    func deviceInquiryComplete(_ sender: IOBluetoothDeviceInquiry!, error: IOReturn, aborted: Bool) {
        print("Inquiry complete: status=\(error), aborted=\(aborted)")
        complete = true
    }
}

func pump(until deadline: Date, done: () -> Bool) {
    while !done(), Date() < deadline {
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.02))
    }
}

let args = CommandLine.arguments
let address = args.firstIndex(of: "--address").flatMap { args.indices.contains($0 + 1) ? args[$0 + 1] : nil }
var devices: [String: IOBluetoothDevice] = [:]
func add(_ peers: [Any]?, source: String) {
    for case let device as IOBluetoothDevice in peers ?? [] {
        guard let id = device.addressString else { continue }
        print("\(source): \(device.nameOrAddress ?? "?") | \(id) | paired=\(device.isPaired()) connected=\(device.isConnected())")
        devices[id] = device
    }
}
add(IOBluetoothDevice.pairedDevices(), source: "pairedDevices")
add(IOBluetoothDevice.recentDevices(64), source: "recentDevices")

if args.contains("--inquiry") {
    let probe = Probe()
    if let inquiry = IOBluetoothDeviceInquiry(delegate: probe) {
        inquiry.inquiryLength = 8
        inquiry.updateNewDeviceNames = true
        let status = inquiry.start()
        print("Inquiry start: \(status)")
        if status == kIOReturnSuccess {
            pump(until: Date(timeIntervalSinceNow: 14)) { probe.complete }
            if !probe.complete { inquiry.stop() }
            add(inquiry.foundDevices(), source: "inquiry")
        }
    }
}
if let address, let device = IOBluetoothDevice(addressString: address) {
    devices[device.addressString ?? address] = device
}

for (id, device) in devices.sorted(by: { $0.key < $1.key }) {
    let name = device.nameOrAddress ?? "?"
    let candidate = name.localizedCaseInsensitiveContains("realme") || name.contains("真我") || address?.replacingOccurrences(of: ":", with: "-").lowercased() == id.lowercased()
    if candidate {
        let previous = device.getLastServicesUpdate()
        let status = device.performSDPQuery(nil)
        print("SDP query \(name) | \(id): \(status)")
        if status == kIOReturnSuccess {
            pump(until: Date(timeIntervalSinceNow: 10)) { device.getLastServicesUpdate() != previous }
            print("SDP updated: \(device.getLastServicesUpdate() != previous)")
        }
    }
    print("SDP cached \(name) | \(id)")
    for case let record as IOBluetoothSDPServiceRecord in device.services ?? [] {
        var channel: BluetoothRFCOMMChannelID = 0
        let status = record.getRFCOMMChannelID(&channel)
        print("  \(record.getServiceName() ?? "unnamed") | classes=\(String(describing: record.getAttributeDataElement(1)?.getValue())) | RFCOMM=\(status == kIOReturnSuccess ? String(channel) : "none")")
        if record.matchesUUID16(0x1200) {
            for (label, attribute): (String, BluetoothSDPServiceAttributeID) in [("Vendor ID", 0x0201), ("Product ID", 0x0202), ("Version", 0x0203), ("Vendor ID source", 0x0205)] {
                print("    \(label): \(String(describing: record.getAttributeDataElement(attribute)?.getNumberValue()))")
            }
        }
    }
}
