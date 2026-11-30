import SwiftUI
import UIKit

/// A picture (a browser's page) at its own ratio: pinch or double-tap to zoom, drag to look around once zoomed. A zoomed picture
/// is a sideways scroll, so the panel's close swipe leaves it alone.
public struct ZoomableFrame: UIViewRepresentable {
    let picture: UIImage
    let label: String

    public init(picture: UIImage, label: String) {
        self.picture = picture
        self.label = label
    }

    public func makeUIView(context: Context) -> ZoomView {
        let view = ZoomView()
        view.show(picture, label: label)
        return view
    }

    public func updateUIView(_ view: ZoomView, context: Context) {
        view.show(picture, label: label)
    }
}

public final class ZoomView: UIScrollView, UIScrollViewDelegate {
    private let image = UIImageView()

    override public init(frame: CGRect) {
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

    override public func layoutSubviews() {
        super.layoutSubviews()
        if zoomScale == 1 { image.frame = bounds; contentSize = bounds.size }
    }

    public func viewForZooming(in scrollView: UIScrollView) -> UIView? { image }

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

/// A small window over a screen, like picture-in-picture: a live dot, a title, a close button and a picture; dragged to
/// any corner of the space it is given (it settles in the nearer one), tapped to `open` what it shows.
public struct PictureWindow: View {
    let title: String
    let picture: UIImage?
    let live: Bool
    let description: String
    let openLabel: String
    let closeLabel: String
    let open: () -> Void
    let close: () -> Void
    @State private var corner = CGPoint(x: 1, y: 0.62)
    @State private var drag: CGSize = .zero
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    public init(title: String, picture: UIImage?, live: Bool, description: String, openLabel: String, closeLabel: String,
                open: @escaping () -> Void, close: @escaping () -> Void) {
        self.title = title
        self.picture = picture
        self.live = live
        self.description = description
        self.openLabel = openLabel
        self.closeLabel = closeLabel
        self.open = open
        self.close = close
    }

    public var body: some View {
        GeometryReader { space in
            let width: CGFloat = 176
            let ratio = picture.map { $0.size.width / max($0.size.height, 1) } ?? 1.6
            let height = width / ratio + 44
            let maxX = max(space.size.width - width - 24, 0)
            let maxY = max(space.size.height - height - 24, 0)
            VStack(spacing: 0) {
                HStack(spacing: 6) {
                    Circle().fill(live ? MousseColor.danger : MousseColor.textMuted).frame(width: 6, height: 6)
                    Text(title).font(MousseType.caption).foregroundStyle(MousseColor.textSecondary).lineLimit(1)
                    Spacer(minLength: 0)
                    IconButton(icon: MousseIcons.close, label: closeLabel, size: 16, action: close)
                }
                .padding(.leading, 10)
                .frame(height: 44)
                Group {
                    if let picture {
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
            .onTapGesture(perform: open)
            .accessibilityElement(children: .contain)
            .accessibilityLabel(description)
            .accessibilityAddTraits(.isButton)
            .accessibilityAction(named: openLabel, open)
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
