import SwiftUI

@main
struct CratarrApp: App {
    var body: some Scene {
        WindowGroup {
            if let server = CratarrConfig.serverURL {
                WebShell(server: server)
            } else {
                MissingAddressView()
            }
        }
    }
}
