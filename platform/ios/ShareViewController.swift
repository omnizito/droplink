import UIKit
import UniformTypeIdentifiers

final class ShareViewController: UIViewController {
    private var started = false
    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        guard !started else { return }
        started = true
        Task {
            do {
                guard let id = Bundle.main.bundleIdentifier, id.hasSuffix(".share"),
                    let root = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier:"group."+String(id.dropLast(6))) else { throw CocoaError(.fileNoSuchFile) }
                let fm = FileManager.default
                let batch = UUID().uuidString
                let staging = root.appendingPathComponent(batch)
                let inbox = root.appendingPathComponent("Inbox")
                try fm.createDirectory(at: staging, withIntermediateDirectories: true)
                defer { try? fm.removeItem(at: staging) }
                let providers = (extensionContext?.inputItems as? [NSExtensionItem] ?? []).flatMap { $0.attachments ?? [] }
                guard !providers.isEmpty else { throw CocoaError(.fileNoSuchFile) }
                for provider in providers {
                    guard let type = provider.registeredTypeIdentifiers.first else { throw CocoaError(.fileReadUnsupportedScheme) }
                    let item = staging.appendingPathComponent(UUID().uuidString)
                    try fm.createDirectory(at:item, withIntermediateDirectories:false)
                    try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void,Error>) in
                        func copy(_ url: URL?, _ error: Error?) {
                            do {
                                if let error = error { throw error }
                                guard let url = url, url.isFileURL else { throw CocoaError(.fileReadUnknown) }
                                let scoped = url.startAccessingSecurityScopedResource()
                                defer { if scoped { url.stopAccessingSecurityScopedResource() } }
                                try fm.copyItem(at: url, to: item.appendingPathComponent(url.lastPathComponent))
                                continuation.resume()
                            } catch { continuation.resume(throwing:error) }
                        }
                        if provider.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier) {
                            provider.loadItem(forTypeIdentifier: UTType.fileURL.identifier, options: nil) { value, error in
                                copy(value as? URL, error)
                            }
                        } else {
                            provider.loadFileRepresentation(forTypeIdentifier: type, completionHandler: copy)
                        }
                    }
                }
                try fm.createDirectory(at:inbox,withIntermediateDirectories:true)
                try fm.moveItem(at:staging,to:inbox.appendingPathComponent(batch))
                let alert = UIAlertController(title:"Ready in DropLink",message:"Open DropLink to choose the receiving device.",preferredStyle:.alert)
                alert.addAction(UIAlertAction(title:"Done",style:.default){ _ in self.extensionContext?.completeRequest(returningItems:nil) })
                present(alert,animated:true)
            } catch { extensionContext?.cancelRequest(withError:error) }
        }
    }
}
