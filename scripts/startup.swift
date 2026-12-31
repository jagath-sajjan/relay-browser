import CoreGraphics
import Foundation

let executable = URL(fileURLWithPath: CommandLine.arguments.dropFirst().first ?? "target/release/relay").standardizedFileURL
guard executable.lastPathComponent == "relay" && FileManager.default.isExecutableFile(atPath: executable.path) else {
    exit(2)
}

func visible(_ pid: pid_t) -> Bool {
    let windows = CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as? [[String: Any]]
    return windows?.contains { item in
        let bounds = item[kCGWindowBounds as String] as? [String: Double]
        return item[kCGWindowOwnerPID as String] as? pid_t == pid
            && item[kCGWindowLayer as String] as? Int == 0
            && (bounds?["Height"] ?? 0) >= 400
    } ?? false
}

func usage(_ pid: pid_t) throws -> (Int, Double) {
    let ps = Process()
    let pipe = Pipe()
    ps.executableURL = URL(fileURLWithPath: "/bin/ps")
    ps.arguments = ["-p", String(pid), "-o", "rss=,time="]
    ps.standardOutput = pipe
    try ps.run()
    ps.waitUntilExit()
    let output = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
    let fields = output.split(whereSeparator: { $0.isWhitespace })
    guard fields.count == 2, let rss = Int(fields[0]) else { exit(3) }
    let seconds = fields[1].split(separator: ":").compactMap { Double($0) }
    return (rss, seconds.reduce(0) { $0 * 60 + $1 })
}

func measure(idle: Bool) throws -> Double {
    let app = Process()
    app.executableURL = executable
    let start = ProcessInfo.processInfo.systemUptime
    try app.run()
    defer {
        if app.isRunning { app.terminate() }
        app.waitUntilExit()
    }
    while !visible(app.processIdentifier) {
        guard app.isRunning && ProcessInfo.processInfo.systemUptime - start < 15 else {
            throw CocoaError(.executableLoad)
        }
        usleep(5000)
    }
    let millis = (ProcessInfo.processInfo.systemUptime - start) * 1000
    if idle {
        Thread.sleep(forTimeInterval: 3)
        let (_, before) = try usage(app.processIdentifier)
        Thread.sleep(forTimeInterval: 10)
        let (rss, after) = try usage(app.processIdentifier)
        print(String(format: "Host RSS %d KiB, CPU %.2f s over 10 s", rss, after - before))
    }
    return millis
}

var results: [Double] = []
for i in 0...7 {
    let ms = try measure(idle: i == 7)
    print(String(format: "Launch %d %.1f ms", i + 1, ms))
    if i > 0 { results.append(ms) }
}
print(String(format: "Warm median %.1f ms", results.sorted()[3]))
