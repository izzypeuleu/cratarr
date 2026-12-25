import SwiftUI

/// P2.6 — the first-run entry screen: this is where the owner tells the app where their own
/// Cratarr server lives. It appears when neither the stored preference nor the build setting has
/// an address, and its one rule is shared with the store: `ServerAddress.normalize`, so what this
/// screen accepts is exactly what `Prefs` keeps and `WebShell` loads.
struct ServerAddressEntryView: View {
    /// Called with the validated address once the user saves. `CratarrApp` stores it via `Prefs`
    /// and switches to the web shell; the view itself touches no persistence.
    let onSave: (String) -> Void

    @State private var text: String = ""
    @State private var rejected: String?

    /// The one validation rule. Non-nil means the Save button may fire.
    private var validAddress: String? { ServerAddress.normalize(text) }

    var body: some View {
        Form {
            Section {
                TextField("https://your-server.example", text: $text)
                    .keyboardType(.URL)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
            } footer: {
                if let rejected {
                    Label(rejected, systemImage: "exclamationmark.triangle")
                } else {
                    Text("The address of your own Cratarr server, e.g. https://cratarr.example.")
                }
            }
            Section {
                Button("Save") {
                    guard let address = validAddress else { return }
                    onSave(address)
                }
                .disabled(validAddress == nil)
            }
        }
        .navigationTitle("Server address")
    }
}
