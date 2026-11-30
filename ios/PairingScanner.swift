import AVFoundation
import SwiftUI

struct PairingScanner: UIViewControllerRepresentable {
    let onScan: (String) -> Void
    let onUnavailable: () -> Void

    func makeUIViewController(context: Context) -> ScannerController {
        ScannerController(onScan: onScan, onUnavailable: onUnavailable)
    }

    func updateUIViewController(_ controller: ScannerController, context: Context) {}

    static func dismantleUIViewController(_ controller: ScannerController, coordinator: ()) {
        controller.stop()
    }
}

final class ScannerController: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
    private let session = AVCaptureSession()
    private let queue = DispatchQueue(label: "work.mousse.mobile.camera")
    private let onScan: (String) -> Void
    private let onUnavailable: () -> Void
    private var preview: AVCaptureVideoPreviewLayer?
    private var active = true

    init(onScan: @escaping (String) -> Void, onUnavailable: @escaping () -> Void) {
        self.onScan = onScan
        self.onUnavailable = onUnavailable
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { nil }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized:
            configure()
        case .notDetermined:
            AVCaptureDevice.requestAccess(for: .video) { [weak self] allowed in
                DispatchQueue.main.async {
                    guard let self, self.active else { return }
                    if allowed { self.configure() } else { self.onUnavailable() }
                }
            }
        default:
            DispatchQueue.main.async { [weak self] in
                guard let self, self.active else { return }
                self.onUnavailable()
            }
        }
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        preview?.frame = view.bounds
    }

    private func configure() {
        let preview = AVCaptureVideoPreviewLayer(session: session)
        preview.videoGravity = .resizeAspectFill
        preview.frame = view.bounds
        view.layer.addSublayer(preview)
        self.preview = preview
        queue.async { [weak self] in
            guard let self else { return }
            guard let camera = AVCaptureDevice.default(for: .video),
                  let input = try? AVCaptureDeviceInput(device: camera),
                  self.session.canAddInput(input) else { return self.unavailable() }
            self.session.addInput(input)
            let output = AVCaptureMetadataOutput()
            guard self.session.canAddOutput(output) else { return self.unavailable() }
            self.session.addOutput(output)
            guard output.availableMetadataObjectTypes.contains(.qr) else { return self.unavailable() }
            output.setMetadataObjectsDelegate(self, queue: .main)
            output.metadataObjectTypes = [.qr]
            self.session.startRunning()
        }
    }

    private func unavailable() {
        DispatchQueue.main.async { [weak self] in
            guard let self, self.active else { return }
            self.onUnavailable()
        }
    }

    func stop() {
        guard active else { return }
        active = false
        let session = session
        queue.async { session.stopRunning() }
    }

    func metadataOutput(_ output: AVCaptureMetadataOutput, didOutput objects: [AVMetadataObject],
                        from connection: AVCaptureConnection) {
        guard active, let code = (objects.first as? AVMetadataMachineReadableCodeObject)?.stringValue else { return }
        stop()
        onScan(code)
    }
}
