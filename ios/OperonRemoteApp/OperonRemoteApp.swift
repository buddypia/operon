import SwiftUI

@main
struct OperonRemoteApp: App {
    @StateObject private var manager = RemoteConnectionManager()

    var body: some Scene {
        WindowGroup {
            RootView()
                .environmentObject(manager)
                .preferredColorScheme(.dark)
        }
    }
}
