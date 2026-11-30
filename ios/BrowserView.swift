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

/// The browser's picture at its own ratio: pinch or double-tap to zoom, drag to look around once zoomed. A zoomed picture
/// is a sideways scroll, so the panel's close swipe leaves it alone.
struct ZoomableFrame: UIViewRepresentable {
    let picture: UIImage
    let label: String

    func makeUIView(context: Context) -> ZoomView {
        let view = ZoomView()
        view.show(picture, label: label)
        return view
    }

    func updateUIView(_ view: ZoomView, context: Context) {
        view.show(picture, label: label)
    }
}

final class ZoomView: UIScrollView, UIScrollViewDelegate {
    private let image = UIImageView()

    override init(frame: CGRect) {
        super.init(frame: frame)
        delegate = self
        minimumZoomScale = 1
        maximumZoomScale = 5
        bouncesZoom = true
        showsHorizontalScrollIndicator = false
        showsVerticalScrollIndicator = false
        backgroundColor = .white
        layer.cornerRadius = MousseTokens.radiusControl
        layer.cornerCurve = .continuous
        clipsToBounds = true
        image.contentMode = .scaleAspectFit
        image.isAccessibilityElement = true
        image.accessibilityTraits = .image
        addSubview(image)
        let double = UITapGestureRecognizer(target: self, action: #selector(doubleTapped(_:)))
        double.numberOfTapsRequired = 2
        addGestureRecognizer(double)
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    func show(_ picture: UIImage, label: String) {
        if image.image !== picture { image.image = picture }
        image.accessibilityLabel = label
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        if zoomScale == 1 { image.frame = bounds; contentSize = bounds.size }
    }

    func viewForZooming(in scrollView: UIScrollView) -> UIView? { image }

    @objc private func doubleTapped(_ recognizer: UITapGestureRecognizer) {
        if zoomScale > 1 {
            setZoomScale(1, animated: true)
        } else {
            let point = recognizer.location(in: image)
            let size = CGSize(width: bounds.width / 2.5, height: bounds.height / 2.5)
            zoom(to: CGRect(x: point.x - size.width / 2, y: point.y - size.height / 2, width: size.width, height: size.height), animated: true)
        }
    }
}

/// The bot's browser in a small window over the chat, like picture-in-picture: view only, dragged to any corner, tapped
/// to open the panel's Browser, closed with its X.
struct BrowserMiniPlayer: View {
    let shown: BrowserShown?
    let botName: String
    let expand: () -> Void
    let close: () -> Void
    @State private var corner = CGPoint(x: 1, y: 0.62)
    @State private var drag: CGSize = .zero
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        GeometryReader { space in
            let width: CGFloat = 176
            let ratio = shown?.picture.map { $0.size.width / max($0.size.height, 1) } ?? 1.6
            let height = width / ratio + 44
            let maxX = max(space.size.width - width - 24, 0)
            let maxY = max(space.size.height - height - 24, 0)
            VStack(spacing: 0) {
                HStack(spacing: 6) {
                    Circle().fill(shown?.view.state == .live ? MousseColor.danger : MousseColor.textMuted).frame(width: 6, height: 6)
                    Text(shown?.view.title ?? "Browser").font(MousseType.caption).foregroundStyle(MousseColor.textSecondary).lineLimit(1)
                    Spacer(minLength: 0)
                    IconButton(icon: MousseIcons.close, label: "Stop watching", size: 16, action: close)
                }
                .padding(.leading, 10)
                .frame(height: 44)
                Group {
                    if let picture = shown?.picture {
                        Image(uiImage: picture).resizable().aspectRatio(contentMode: .fit).background(Color.white)
                    } else {
                        ZStack { MousseColor.sunken; Spinner(size: 16, color: MousseColor.textMuted) }
                            .aspectRatio(ratio, contentMode: .fit)
                    }
                }
                .frame(width: width)
            }
            .frame(width: width)
            .background(MousseColor.elevated)
            .clipShape(RoundedRectangle(cornerRadius: MousseTokens.radiusCard, style: .continuous))
            .shadow(color: .black.opacity(0.35), radius: 12, y: 4)
            .contentShape(Rectangle())
            .onTapGesture(perform: expand)
            .accessibilityElement(children: .contain)
            .accessibilityLabel("\(botName)'s browser, live")
            .accessibilityAddTraits(.isButton)
            .accessibilityAction(named: "Open the browser", expand)
            .offset(x: 12 + corner.x * maxX + drag.width, y: 12 + corner.y * maxY + drag.height)
            .gesture(
                DragGesture(minimumDistance: 6)
                    .onChanged { drag = $0.translation }
                    .onEnded { value in
                        let x = corner.x * maxX + value.translation.width
                        let y = corner.y * maxY + value.translation.height
                        // Settles in the nearer corner, so it never sits over the middle of the chat.
                        withAnimation(reduceMotion ? nil : .spring(response: 0.3, dampingFraction: 0.85)) {
                            corner = CGPoint(x: x > maxX / 2 ? 1 : 0, y: y > maxY / 2 ? 1 : 0)
                            drag = .zero
                        }
                    }
            )
        }
    }
}
