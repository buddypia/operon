import LocalAuthentication
import SwiftUI

struct RootView: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @Environment(\.scenePhase) private var scenePhase
    @AppStorage("operon.biometric_lock") private var biometricLockEnabled: Bool = false
    @State private var isUnlocked: Bool = false
    @State private var biometricError: String?
    @StateObject private var router = AppRouter()

    var body: some View {
        ZStack {
            OperonPalette.bgWindow.ignoresSafeArea()

            if biometricLockEnabled && !isUnlocked {
                biometricGateView
            } else if manager.pairedHost == nil {
                NavigationStack {
                    PairingView()
                }
            } else {
                NavigationStack(path: $router.path) {
                    HomeView()
                        .navigationDestination(for: Route.self) { route in
                            switch route {
                            case .group(let id):
                                GroupView(groupId: id)
                            case .project(let id):
                                ProjectView(projectId: id)
                            case .session(let id):
                                SessionView(sessionId: id).id(id)
                            case .settings:
                                SettingsView()
                            }
                        }
                }
                .environmentObject(router)
                .tint(OperonPalette.accent)
            }

            if scenePhase != .active {
                privacyShieldView
            }
        }
        .sheet(item: $manager.authChallenge) { challenge in
            OwnerLoginView(challenge: challenge)
                .environmentObject(manager)
        }
        .sheet(isPresented: $manager.showingScanner) {
            QRScannerSheet { scannedUri in
                manager.showingScanner = false
                manager.pairFromUri(scannedUri, deviceName: nil)
            }
        }
        .onAppear {
            if !biometricLockEnabled {
                isUnlocked = true
                manager.startupIfNeeded()
            } else {
                authenticateBiometrics()
            }
        }
        .onChange(of: scenePhase) { _, newPhase in
            if newPhase == .background && biometricLockEnabled {
                isUnlocked = false
            } else if newPhase == .active {
                if !biometricLockEnabled || isUnlocked {
                    manager.startupIfNeeded()
                } else {
                    authenticateBiometrics()
                }
            }
        }
    }

    private var biometricGateView: some View {
        VStack(spacing: 18) {
            Image(systemName: "faceid")
                .font(.system(size: 48))
                .foregroundStyle(OperonPalette.accent)
            Text("Operon Remote はロックされています")
                .font(.headline)
                .foregroundStyle(OperonPalette.text)
            if let biometricError {
                Text(biometricError)
                    .font(.footnote)
                    .foregroundStyle(OperonPalette.danger)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, 24)
            }
            Button {
                authenticateBiometrics()
            } label: {
                Label("Face ID / パスコードで解除", systemImage: "lock.open")
                    .fontWeight(.semibold)
                    .padding(.horizontal, 20)
                    .padding(.vertical, 12)
            }
            .buttonStyle(.borderedProminent)
            .tint(OperonPalette.accent)
        }
        .padding()
    }

    private var privacyShieldView: some View {
        ZStack {
            OperonPalette.bgWindow.ignoresSafeArea()
            VStack(spacing: 12) {
                Image(systemName: "lock.shield.fill")
                    .font(.system(size: 44))
                    .foregroundStyle(OperonPalette.accent)
                Text("Operon Remote")
                    .font(.headline)
                    .foregroundStyle(OperonPalette.text)
            }
        }
        .accessibilityHidden(true)
    }

    private func authenticateBiometrics() {
        let context = LAContext()
        var authError: NSError?
        let reason = "Operon Remoteへのアクセスを保護します。"
        guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: &authError) else {
            // Fail closed: never unlock when biometric/passcode protection is enabled
            // and device authentication cannot be evaluated.
            biometricError = authError?.localizedDescription
                ?? "デバイス認証を利用できません。iOSの「設定」でパスコードまたはFace IDを有効にしてください。"
            isUnlocked = false
            return
        }
        context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason) { success, err in
            Task { @MainActor in
                if success {
                    biometricError = nil
                    isUnlocked = true
                    manager.startupIfNeeded()
                } else {
                    biometricError = err?.localizedDescription ?? "認証がキャンセルされました。"
                }
            }
        }
    }
}
