import LocalAuthentication
import OperonRemoteKit
import SwiftUI

struct RootView: View {
    @EnvironmentObject private var manager: RemoteConnectionManager
    @Environment(\.scenePhase) private var scenePhase
    @Environment(\.horizontalSizeClass) private var widthClass
    @Environment(\.verticalSizeClass) private var heightClass
    @State private var isUnlocked: Bool = false
    @State private var biometricError: String?
    @StateObject private var router = AppRouter()
    @State private var columns: NavigationSplitViewVisibility = .all
    @State private var filter = WorkspaceFilter()
    @State private var search = ""

    private var isLocked: Bool {
        manager.biometricLockEnabled && !isUnlocked
    }

    private var authChallengeBinding: Binding<AuthChallenge?> {
        Binding(
            get: { isLocked ? nil : manager.authChallenge },
            set: { manager.authChallenge = $0 }
        )
    }

    private var scannerBinding: Binding<Bool> {
        Binding(
            get: { isLocked ? false : manager.showingScanner },
            set: { manager.showingScanner = $0 }
        )
    }

    var body: some View {
        ZStack {
            OperonPalette.bgWindow.ignoresSafeArea()

            if isLocked {
                biometricGateView
            } else if manager.pairedHost == nil {
                NavigationStack {
                    PairingView()
                }
            } else {
                workspace
                    .environmentObject(router)
            }

            if scenePhase != .active {
                privacyShieldView
            }
        }
        .sheet(item: authChallengeBinding) { challenge in
            OwnerLoginView(challenge: challenge)
                .environmentObject(manager)
        }
        .onChange(of: manager.pairedHost?.channelId) { _, _ in
            router.reset()
            filter = WorkspaceFilter()
            search = ""
        }
        .sheet(isPresented: scannerBinding) {
            QRScannerSheet { scannedUri in
                manager.showingScanner = false
                manager.pairFromUri(scannedUri, deviceName: nil)
            }
        }
        .onAppear {
            RemoteFileTempStorage.purgeAll()
            if !manager.biometricLockEnabled {
                isUnlocked = true
                manager.startupIfNeeded()
            } else {
                authenticateBiometrics()
            }
        }
        .onChange(of: scenePhase) { _, newPhase in
            if newPhase == .background {
                RemoteFileTempStorage.purgeAll()
                if manager.biometricLockEnabled {
                    isUnlocked = false
                    manager.pauseForLock()
                }
            } else if newPhase == .active {
                if !manager.biometricLockEnabled || isUnlocked {
                    manager.startupIfNeeded()
                } else {
                    authenticateBiometrics()
                }
            }
        }
        .tint(OperonPalette.accent)
    }

    @ViewBuilder
    private var workspace: some View {
        if widthClass == .regular && heightClass != .compact {
            NavigationSplitView(columnVisibility: $columns) {
                HomeView(filter: $filter)
                    .navigationSplitViewColumnWidth(min: 320, ideal: 350, max: 460)
            } detail: {
                NavigationStack(path: $router.path) {
                    SessionPickerList(currentSessionId: nil, filter: $filter, search: $search, showFilters: false) { id in
                        router.open(.session(id))
                    }
                    .navigationTitle("開いているセッション")
                    .navigationDestination(for: Route.self, destination: destination)
                }
            }
            .navigationSplitViewStyle(.balanced)
        } else {
            NavigationStack(path: $router.path) {
                HomeView(filter: $filter)
                    .navigationDestination(for: Route.self, destination: destination)
            }
        }
    }

    @ViewBuilder
    private func destination(_ route: Route) -> some View {
        switch route {
        case .group(let id): GroupView(groupId: id)
        case .project(let id): ProjectView(projectId: id)
        case .session(let id): SessionView(sessionId: id).id(id)
        case .settings: SettingsView()
        }
    }

    private var biometricGateView: some View {
        VStack(spacing: 18) {
            Image(systemName: "faceid")
                .font(.system(size: 48))
                .foregroundStyle(OperonPalette.accent)
            Text("Operon Remote はロックされています")
                .font(.headline)
                .foregroundStyle(OperonPalette.textStrong)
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
                    .frame(minHeight: 36)
            }
            .buttonStyle(.prominentTarget)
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
                    .foregroundStyle(OperonPalette.textStrong)
            }
        }
        .accessibilityHidden(true)
    }

    private func authenticateBiometrics() {
        let context = LAContext()
        var authError: NSError?
        let reason = String(localized: "Operon Remote へのアクセスを保護します。")
        guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: &authError) else {
            // Fail closed: never unlock when biometric/passcode protection is enabled
            // and device authentication cannot be evaluated.
            biometricError = authError?.localizedDescription
                ?? String(localized: "デバイス認証を利用できません。iOS の「設定」でパスコードまたは Face ID を有効にしてください。")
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
                    biometricError = err?.localizedDescription ?? String(localized: "認証がキャンセルされました。")
                }
            }
        }
    }
}
