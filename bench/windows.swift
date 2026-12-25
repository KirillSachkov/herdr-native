// Prints "pid width height" for every ordinary window on the screen, front to back.
import CoreGraphics
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
for w in list where (w[kCGWindowLayer as String] as? Int) == 0 {
    guard let pid = w[kCGWindowOwnerPID as String] as? Int, let b = w[kCGWindowBounds as String] as? [String: Double] else { continue }
    print(pid, Int(b["Width"] ?? 0), Int(b["Height"] ?? 0))
}
