import AppKit

enum Runtime {
    static let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "Unknown"
    static let host = Bundle.main.url(forAuxiliaryExecutable: "sand-host")
    static let example = Bundle.main.resourceURL?.appendingPathComponent("DemoMod", isDirectory: true)

    static func command(for mod: URL, check: Bool, updates: Bool = false) throws -> Process {
        guard let host = host else {
            throw NSError(domain: "SandEngine", code: 1, userInfo: [
                NSLocalizedDescriptionKey: "The bundled Sand Engine runtime is missing."
            ])
        }
        let process = Process()
        if updates && !check, let updater = Bundle.main.url(forAuxiliaryExecutable: "sand-update") {
            process.executableURL = updater
            process.arguments = ["--mac-app-run", mod.path]
        } else {
            process.executableURL = host
            process.arguments = ["--home", mod.path, "--offline"] + (check ? ["--check"] : [])
        }
        // The Finder app never inherits shell overrides for models, downloads, or save paths.
        process.environment = ProcessInfo.processInfo.environment.filter {
            !$0.key.hasPrefix("SANDCLOCK_") && !$0.key.hasPrefix("DYLD_")
        }
        return process
    }

    static func validate(_ mod: URL) throws {
        let process = try command(for: mod, check: true)
        let log = Pipe()
        process.standardError = log
        try process.run()
        let data = log.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        let diagnostic = String(decoding: data, as: UTF8.self)
        guard process.terminationStatus == 0, diagnostic.contains("OK – world") else {
            throw NSError(domain: "SandEngine", code: 2, userInfo: [
                NSLocalizedDescriptionKey: diagnostic.isEmpty ? "No valid JSON mod was found." : diagnostic
            ])
        }
    }
}

final class Launcher: NSObject, NSApplicationDelegate {
    private var window: NSWindow?
    private var running: Process?
    private let runDemo = NSButton(title: "Open Demo", target: nil, action: nil)
    private let openMod = NSButton(title: "Choose Mod Folder…", target: nil, action: nil)
    private let status = NSTextField(labelWithString: "Offline. Your mods and saves remain untouched.")
    private let updates = NSButton(checkboxWithTitle: "Check for verified host updates before launch", target: nil, action: nil)
    private let updatePreference = "verifiedHostUpdates"


    func applicationDidFinishLaunching(_ notification: Notification) {
        installMenus()
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 494, height: 304),
            styleMask: [.titled, .closable, .miniaturizable],
            backing: .buffered, defer: false
        )
        self.window = window
        window.title = "Sand Engine"
        window.isReleasedWhenClosed = false

        let icon = NSImageView(image: NSApp.applicationIconImage)
        icon.imageScaling = .scaleProportionallyUpOrDown
        icon.widthAnchor.constraint(equalToConstant: 64).isActive = true
        icon.heightAnchor.constraint(equalToConstant: 64).isActive = true

        let title = NSTextField(labelWithString: "Sand Engine")
        title.font = .systemFont(ofSize: 28, weight: .semibold)
        let subtitle = NSTextField(labelWithString: "App version " + Runtime.version + "   ·   macOS")
        subtitle.font = .monospacedSystemFont(ofSize: 12, weight: .regular)
        subtitle.textColor = .secondaryLabelColor
        let headings = NSStackView(views: [title, subtitle])
        headings.orientation = .vertical
        headings.alignment = .leading
        headings.spacing = 4
        let header = NSStackView(views: [icon, headings])
        header.orientation = .horizontal
        header.alignment = .centerY
        header.spacing = 14

        let guide = NSTextField(wrappingLabelWithString:
            "Try a built-in pixel world, or open a JSON mod such as Sandclock.")
        guide.font = .systemFont(ofSize: 14)
        runDemo.target = self
        runDemo.action = #selector(demo)
        runDemo.keyEquivalent = "\r"
        openMod.target = self
        openMod.action = #selector(pick)
        let buttons = NSStackView(views: [runDemo, openMod])
        buttons.orientation = .horizontal
        buttons.spacing = 12

        status.font = .systemFont(ofSize: 12)
        status.textColor = .secondaryLabelColor
        updates.target = self
        updates.action = #selector(updatePreferenceChanged)
        updates.state = UserDefaults.standard.bool(forKey: updatePreference) ? .on : .off
        updates.toolTip = "Only the host can update. Install a new DMG to update this app wrapper."
        if updates.state == .on { status.stringValue = "Host signature is checked before any update is run." }
        let stack = NSStackView(views: [header, guide, buttons, updates, status])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 18
        stack.translatesAutoresizingMaskIntoConstraints = false
        let content = window.contentView!
        content.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: content.leadingAnchor, constant: 28),
            stack.trailingAnchor.constraint(equalTo: content.trailingAnchor, constant: -28),
            stack.topAnchor.constraint(equalTo: content.topAnchor, constant: 24),
        ])
        window.center()
        window.makeKeyAndOrderFront(nil)
    }

    private func installMenus() {
        let bar = NSMenu()
        let application = NSMenuItem()
        let menu = NSMenu()
        menu.addItem(withTitle: "About Sand Engine",
                     action: #selector(NSApplication.orderFrontStandardAboutPanel(_:)),
                     keyEquivalent: "")
        menu.addItem(.separator())
        menu.addItem(withTitle: "Hide Sand Engine", action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        menu.addItem(withTitle: "Quit Sand Engine", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        application.submenu = menu
        bar.addItem(application)

        let file = NSMenuItem()
        let fileMenu = NSMenu(title: "File")
        fileMenu.addItem(withTitle: "Choose Mod Folder…", action: #selector(pick), keyEquivalent: "o").target = self
        fileMenu.addItem(withTitle: "Open Demo", action: #selector(demo), keyEquivalent: "").target = self
        file.submenu = fileMenu
        bar.addItem(file)
        NSApp.mainMenu = bar
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }

    @objc private func updatePreferenceChanged() {
        let enabled = updates.state == .on
        UserDefaults.standard.set(enabled, forKey: updatePreference)
        status.stringValue = enabled
            ? "Host signature is checked before any update is run."
            : "Offline. Your mods and saves remain untouched."
    }

    @objc private func demo() {
        guard let path = Runtime.example else { return }
        launch(path)
    }

    @objc private func pick() {
        guard let window = window else { return }
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.message = "Choose the mod folder containing core/ and, if present, mod.json."
        panel.prompt = "Open Mod"
        panel.beginSheetModal(for: window) { response in
            if response == .OK, let mod = panel.url { self.launch(mod) }
        }
    }

    private func launch(_ mod: URL) {
        guard running == nil else { return }
        do {
            let autoUpdate = updates.state == .on
            if !autoUpdate { try Runtime.validate(mod) }
            let process = try Runtime.command(for: mod, check: false, updates: autoUpdate)
            process.terminationHandler = { [weak self] completed in
                DispatchQueue.main.async {
                    guard let self = self else { return }
                    self.running = nil
                    self.runDemo.isEnabled = true
                    self.openMod.isEnabled = true
                    self.updates.isEnabled = true
                    self.status.stringValue = completed.terminationStatus == 0
                        ? "Ready to open another mod."
                        : "The selected mod could not run. Try the demo or another folder."
                }
            }
            try process.run()
            running = process
            runDemo.isEnabled = false
            openMod.isEnabled = false
            updates.isEnabled = false
            status.stringValue = autoUpdate
                ? "Checking for a signed host, then opening the simulation…"
                : "Simulation running. Close it to open another mod."
        } catch {
            let alert = NSAlert()
            alert.messageText = "Could not open this mod"
            alert.informativeText = error.localizedDescription
            alert.alertStyle = .warning
            if let window = window { alert.beginSheetModal(for: window) }
        }
    }
}

if CommandLine.arguments.dropFirst() == ["--verify-bundle"] {
    do {
        guard let example = Runtime.example else { throw CocoaError(.fileNoSuchFile) }
        try Runtime.validate(example)
        print("Sand Engine \(Runtime.version) launcher and bundled demo OK")
    } catch {
        fputs("Sand Engine launcher: \(error.localizedDescription)\n", stderr)
        exit(1)
    }
} else {
    let app = NSApplication.shared
    let launcher = Launcher()
    app.setActivationPolicy(.regular)
    app.delegate = launcher
    app.run()
}
