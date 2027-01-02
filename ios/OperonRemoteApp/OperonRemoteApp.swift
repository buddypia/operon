import SwiftUI

@main
struct OperonRemoteApp: App {
    @State private var manager = RemoteConnectionManager()

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(manager)
                .preferredColorScheme(.dark)
        }
    }
}
