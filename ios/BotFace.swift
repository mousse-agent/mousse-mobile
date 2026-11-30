import SwiftUI
import UIKit

/// A bot's face from its row: the library's `FaceView` with the row's layers, look and picture. A face picture the
/// desktop drew of the look is replaced by the live drawing; any other `face.png` wins and moves as a whole.
struct BotFace: View {
    let row: MobileBotRow
    let picture: UIImage?
    var size: CGFloat = MousseTokens.faceList
    var label: String? = nil
    var motion: FaceMotion = .live
    var happy = false

    init(row: MobileBotRow, picture: UIImage?, size: CGFloat = MousseTokens.faceList, label: String? = nil,
         motion: FaceMotion = .live, happy: Bool = false) {
        self.row = row
        self.picture = picture
        self.size = size
        self.label = label
        self.motion = motion
        self.happy = happy
    }

    static func key(owner: String, row: MobileBotRow) -> String {
        ["botFace", owner, row.id, row.appearance].map { "\($0.utf8.count):\($0)" }.joined()
    }

    /// Reads the bot's saved face picture once per look, keeping it in the bounded picture cache. The desktop's own
    /// drawing of the look isn't fetched: the phone draws the look live.
    static func load(owner: String, row: MobileBotRow, watcher: MobileBots?) async -> UIImage? {
        let key = key(owner: owner, row: row)
        if let cached = threadPictures.object(forKey: key as NSString) { return cached }
        guard !row.faceDrawn, let bytes = await watcher?.face(bot: row.id), !Task.isCancelled else { return nil }
        return cachePicture(bytes, key: key)
    }

    var body: some View {
        // The state comes from the layers; "idle" is only used when the row has none.
        FaceView(layers: row.faceLayers, look: FaceLook(appearance: row.appearance, state: "idle"), picture: picture,
                 pictureIsLook: row.faceDrawn, seed: javaHash(row.id), size: size, label: label, motion: motion, happy: happy)
    }
}

/// Loads a bot's saved face picture through the bots watch, then draws the face.
struct LoadedBotFace: View {
    let owner: String
    let row: MobileBotRow
    let watcher: MobileBots?
    var size: CGFloat = MousseTokens.faceList
    var motion: FaceMotion = .live
    var happy = false
    @State private var picture: UIImage?

    var body: some View {
        BotFace(row: row, picture: picture, size: size, motion: motion, happy: happy)
            .task(id: watcher == nil ? nil : BotFace.key(owner: owner, row: row) + (row.faceDrawn ? "/drawn" : "")) {
                picture = await BotFace.load(owner: owner, row: row, watcher: watcher)
            }
    }
}
