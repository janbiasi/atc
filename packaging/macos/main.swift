// atc shim for macOS. UNTESTED: written without access to a Mac.
//
// macOS hands links to the default browser as Apple Events, not as
// command-line arguments, so a plain CLI cannot be the default browser.
// This tiny background app receives the events and runs
//   atc open --source <app name> --source <bundle id> URL
// with the atc binary that build.sh copies next to it in the bundle.

import AppKit

final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationWillFinishLaunching(_ notification: Notification) {
        NSAppleEventManager.shared().setEventHandler(
            self,
            andSelector: #selector(handleGetURL(_:reply:)),
            forEventClass: AEEventClass(kInternetEventClass),
            andEventID: AEEventID(kAEGetURL))
    }

    // Links (http/https) from other apps.
    @objc func handleGetURL(_ event: NSAppleEventDescriptor, reply: NSAppleEventDescriptor) {
        guard let url = event.paramDescriptor(forKeyword: AEKeyword(keyDirectObject))?.stringValue else { return }
        var sources: [String] = []
        if let pid = event.attributeDescriptor(forKeyword: AEKeyword(keySenderPIDAttr))?.int32Value,
           let app = NSRunningApplication(processIdentifier: pid) {
            if let name = app.localizedName { sources.append(name) }
            if let id = app.bundleIdentifier { sources.append(id) }
        }
        run([url], sources: sources)
    }

    // .html files opened with atc.
    func application(_ application: NSApplication, open urls: [URL]) {
        run(urls.map { $0.isFileURL ? $0.path : $0.absoluteString }, sources: [])
    }

    private func run(_ urls: [String], sources: [String]) {
        guard let atc = Bundle.main.path(forAuxiliaryExecutable: "atc") else {
            NSLog("atc shim: atc binary missing from the app bundle")
            return
        }
        var args = ["open"]
        for s in sources { args += ["--source", s] }
        args += urls
        let p = Process()
        p.executableURL = URL(fileURLWithPath: atc)
        p.arguments = args
        do { try p.run() } catch { NSLog("atc shim: \(error)") }
    }
}

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.prohibited)
app.run()
