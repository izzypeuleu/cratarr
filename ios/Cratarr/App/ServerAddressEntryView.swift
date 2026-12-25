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

    /// The one validation rule. Non-nil means the Save button may fire.
    private var validAddress: String? { ServerAddress.normalize(text) }

    /// Something was typed and it is not an address yet. Shown as the reason Save is disabled — a
    /// greyed-out button on its own tells the user nothing.
    private var complaint: String? {
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, validAddress == nil else {
            return nil
        }
        return "That is not an address the app can use — it needs http:// or https:// and a host."
    }

    var body: some View {
        // A NavigationStack, because `.navigationTitle` on a Form inside WindowGroup is silently
        // dropped: no stack, no title.
        NavigationStack {
            Form {
                Section {
                    TextField("https://your-server.example", text: $text)
                        .keyboardType(.URL)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                } footer: {
                    if let complaint {
                        Label(complaint, systemImage: "exclamationmark.triangle")
                            .foregroundStyle(.secondary)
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
}
