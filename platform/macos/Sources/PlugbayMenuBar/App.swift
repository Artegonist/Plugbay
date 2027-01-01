import AppKit
import PlugbayMenuCore
import SwiftUI

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    let state = MenuState(preview: CommandLine.arguments.contains("--preview") || CommandLine.arguments.contains("--preview-realme"),
                          previewRealme: CommandLine.arguments.contains("--preview-realme"))
    private var ending = false
    func applicationDidFinishLaunching(_ notification: Notification) {
        state.shutdown = { NSApp.terminate(nil) }
        if let index = CommandLine.arguments.firstIndex(of: "--render-preview"),
           CommandLine.arguments.indices.contains(index + 1) {
            let view = NSHostingView(rootView: MenuContent(state: state, engine: state.engine))
            view.frame = NSRect(origin: .zero, size: view.fittingSize)
            view.layoutSubtreeIfNeeded()
            if let bitmap = view.bitmapImageRepForCachingDisplay(in: view.bounds) {
                view.cacheDisplay(in: view.bounds, to: bitmap)
                if let data = bitmap.representation(using: .png, properties: [:]) {
                    try? data.write(to: URL(fileURLWithPath: CommandLine.arguments[index + 1]))
                }
            }
            NSApp.terminate(nil)
        }
    }
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard !ending else { return .terminateLater }
        guard state.engine.ownsAudio else { return .terminateNow }
        ending = true
        DispatchQueue.main.async {
            self.state.engine.stop { sender.reply(toApplicationShouldTerminate: true) }
        }
        return .terminateLater
    }
}

@main
struct PlugbayMenuBarApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    var body: some Scene {
        MenuBarExtra("Plugbay", systemImage: "headphones") {
            MenuContent(state: delegate.state, engine: delegate.state.engine)
        }.menuBarExtraStyle(.window)
    }
}
