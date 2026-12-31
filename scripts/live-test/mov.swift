import AVFoundation
let a = AVURLAsset(url: URL(fileURLWithPath: CommandLine.arguments[1])); let s = DispatchSemaphore(value: 0)
Task { let d = try await a.load(.duration).seconds; let t = try await a.loadTracks(withMediaType: .video).first; let z = try await t?.load(.naturalSize); print("时长", d, "画面", z as Any); s.signal() }; s.wait()
