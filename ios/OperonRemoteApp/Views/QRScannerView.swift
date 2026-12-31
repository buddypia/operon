import AVFoundation
import SwiftUI

struct QRScannerSheet: View {
    @Environment(\.dismiss) private var dismiss
    let onScanned: (String) -> Void
    @State private var cameraUnavailable: String?

    var body: some View {
        NavigationStack {
            ZStack {
                OperonPalette.bgWindow.ignoresSafeArea()

                if let cameraUnavailable {
                    VStack(spacing: 12) {
                        Image(systemName: "camera.fill")
                            .font(.largeTitle)
                            .foregroundStyle(OperonPalette.textMuted)
                        Text(cameraUnavailable)
                            .font(.subheadline)
                            .foregroundStyle(OperonPalette.textMuted)
                            .multilineTextAlignment(.center)
                    }
                    .padding()
                } else {
                    QRScannerRepresentable(
                        onCodeScanned: { code in
                            let generator = UIImpactFeedbackGenerator(style: .medium)
                            generator.impactOccurred()
                            onScanned(code)
                        },
                        onCameraError: { message in
                            cameraUnavailable = message
                        }
                    )
                    .ignoresSafeArea()

                    VStack {
                        Spacer()
                        RoundedRectangle(cornerRadius: OperonRadius.card, style: .continuous)
                            .stroke(OperonPalette.accent, lineWidth: 3)
                            .frame(width: 240, height: 240)
                        Spacer()
                        Text("Mac の画面に表示されたペアリング QR コードを枠内に合わせてください。")
                            .font(.footnote)
                            .foregroundStyle(OperonPalette.text)
                            .padding(.horizontal, 16)
                            .padding(.vertical, 10)
                            .background(OperonPalette.scrim)
                            .clipShape(Capsule())
                            .padding(.bottom, 32)
                    }
                }
            }
            .navigationTitle("QR コードを読み取る")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("キャンセル") {
                        dismiss()
                    }
                }
            }
        }
    }
}

private struct QRScannerRepresentable: UIViewControllerRepresentable {
    let onCodeScanned: (String) -> Void
    let onCameraError: (String) -> Void

    func makeUIViewController(context: Context) -> ScannerController {
        let controller = ScannerController()
        controller.onCodeScanned = onCodeScanned
        controller.onCameraError = onCameraError
        return controller
    }

    func updateUIViewController(_ uiViewController: ScannerController, context: Context) {}
}

private final class ScannerController: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
    var onCodeScanned: ((String) -> Void)?
    var onCameraError: ((String) -> Void)?

    private let session = AVCaptureSession()
    private var previewLayer: AVCaptureVideoPreviewLayer?
    private var didEmitCode = false

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = UIColor(OperonPalette.bgWindow)
        checkPermissionAndConfigure()
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        previewLayer?.frame = view.bounds
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        if session.isRunning {
            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                self?.session.stopRunning()
            }
        }
    }

    private func checkPermissionAndConfigure() {
        switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized:
            configureSession()
        case .notDetermined:
            AVCaptureDevice.requestAccess(for: .video) { [weak self] granted in
                DispatchQueue.main.async {
                    if granted {
                        self?.configureSession()
                    } else {
                        self?.onCameraError?(String(localized: "カメラの許可が必要です。設定アプリからカメラへのアクセスを許可してください。"))
                    }
                }
            }
        default:
            onCameraError?(String(localized: "カメラへのアクセスが拒否されています。設定アプリから許可するか、リンクを手動入力してください。"))
        }
    }

    private func configureSession() {
        guard let device = AVCaptureDevice.default(for: .video) else {
            onCameraError?(String(localized: "カメラが見つかりません。リンクを手動入力してください。"))
            return
        }
        do {
            let input = try AVCaptureDeviceInput(device: device)
            if session.canAddInput(input) {
                session.addInput(input)
            }
            let output = AVCaptureMetadataOutput()
            if session.canAddOutput(output) {
                session.addOutput(output)
                output.setMetadataObjectsDelegate(self, queue: .main)
                output.metadataObjectTypes = [.qr]
            }
            let layer = AVCaptureVideoPreviewLayer(session: session)
            layer.videoGravity = .resizeAspectFill
            layer.frame = view.bounds
            view.layer.addSublayer(layer)
            previewLayer = layer

            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                self?.session.startRunning()
            }
        } catch {
            onCameraError?(String(localized: "カメラの初期化に失敗しました: \(error.localizedDescription)"))
        }
    }

    func metadataOutput(
        _ output: AVCaptureMetadataOutput,
        didOutput metadataObjects: [AVMetadataObject],
        from connection: AVCaptureConnection
    ) {
        guard !didEmitCode,
              let obj = metadataObjects.first as? AVMetadataMachineReadableCodeObject,
              obj.type == .qr,
              let raw = obj.stringValue,
              !raw.isEmpty
        else { return }
        didEmitCode = true
        session.stopRunning()
        onCodeScanned?(raw)
    }
}
