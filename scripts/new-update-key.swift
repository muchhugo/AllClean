// Creates the key that signs AllClean updates. Run it once, on your own Mac:
//
//   swift scripts/new-update-key.swift
//
// The private key goes straight to the GitHub secret ALLCLEAN_UPDATE_KEY when the
// GitHub CLI (gh) is installed and signed in; otherwise it is copied to the clipboard
// so you can paste it in GitHub > Settings > Secrets and variables > Actions.
// It is never printed. The public key is printed: it goes into the app's source.
import AppKit
import CryptoKit

let repository = "muchhugo/AllClean"
let secretName = "ALLCLEAN_UPDATE_KEY"

let key = Curve25519.Signing.PrivateKey()
let privateKey = key.rawRepresentation.base64EncodedString()
let publicKey = key.publicKey.rawRepresentation.base64EncodedString()

func saveWithGitHubCLI() -> Bool {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: "/usr/bin/env")
    process.arguments = ["gh", "secret", "set", secretName, "--repo", repository]
    let input = Pipe()
    process.standardInput = input
    process.standardOutput = FileHandle.nullDevice
    process.standardError = FileHandle.nullDevice
    do {
        try process.run()
    } catch {
        return false
    }
    input.fileHandleForWriting.write(Data(privateKey.utf8))
    try? input.fileHandleForWriting.close()
    process.waitUntilExit()
    return process.terminationStatus == 0
}

if saveWithGitHubCLI() {
    print("Private key saved as the GitHub secret \(secretName) in \(repository).")
} else {
    NSPasteboard.general.clearContents()
    NSPasteboard.general.setString(privateKey, forType: .string)
    print("""
    The private key is in your clipboard. In GitHub, open \(repository) > Settings >
    Secrets and variables > Actions > New repository secret, name it \(secretName)
    and paste. Then copy something else so the key leaves the clipboard.
    """)
}
print("\nPublic key (not secret, goes into the app):\n\(publicKey)")
