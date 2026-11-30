import SwiftUI
import UIKit

/// A bot's browser as the phone last heard it, with its newest picture decoded.
struct BrowserShown {
    let view: MobileBrowserView
    let picture: UIImage?
}

/// How closely the phone watches: the panel's full view, or the small window over the chat (less data).
enum BrowserWatch: Equatable {
    case full, mini
    var fps: UInt32 { self == .full ? 5 : 2 }
    var width: UInt32 {
        self == .mini ? 480 : UInt32(min(max(UIScreen.main.bounds.width * UIScreen.main.scale, 480), 1280))
    }
}

/// Watches a bot's browser until the calling task ends; each new picture is decoded off the main thread.
func watchBotBrowser(_ core: CoreObjects, _ sessions: MobileSessions, computer: String, bot: String, watch: BrowserWatch,
                     publish: @MainActor @escaping (BrowserShown?) -> Void) async {
    guard let watcher = try? core.botBrowser(sessions, computer: computer, bot: bot, width: watch.width, fps: watch.fps) else {
        await publish(nil)
        return
    }
    await withTaskCancellationHandler {
        var picture: UIImage?
        var shownBytes: Data?
        var next = watcher.current()
        while !Task.isCancelled {
            if let frame = next.frame {
                if frame.jpeg != shownBytes {
                    let bytes = frame.jpeg
                    picture = await Task.detached(priority: .userInitiated) { UIImage(data: bytes)?.preparingForDisplay() }.value
                    shownBytes = bytes
                }
            } else {
                picture = nil
                shownBytes = nil
            }
            await publish(BrowserShown(view: next, picture: picture))
            next = await watcher.next(after: next.revision)
        }
    } onCancel: {
        watcher.stop()
    }
}

/// The bot's browser in a small window over the chat: view only, tapped to open the panel's Browser, closed with its X.
struct BrowserMiniPlayer: View {
    let shown: BrowserShown?
    let botName: String
    let expand: () -> Void
    let close: () -> Void

    var body: some View {
        PictureWindow(title: shown?.view.title ?? "Browser", picture: shown?.picture, live: shown?.view.state == .live,
                      description: "\(botName)'s browser, live", openLabel: "Open the browser", closeLabel: "Stop watching",
                      open: expand, close: close)
    }
}
