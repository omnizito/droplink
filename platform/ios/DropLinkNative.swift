import Foundation
import Darwin

@_silgen_name("droplink_service_event") private func sendEvent(_ json: UnsafePointer<CChar>)
private var discovery: Bonjour?
private final class Bonjour: NSObject, NetServiceDelegate, NetServiceBrowserDelegate {
    let own = UUID().uuidString
    let browser = NetServiceBrowser()
    var publisher: NetService!
    var resolving = [String: NetService]()

    init(name: String, certificate: String, port: UInt16) {
        super.init()
        publisher = NetService(domain: "local.", type: "_droplink._udp.", name: own, port: Int32(port))
        var properties = ["name": Data(name.prefix(48).utf8), "os": Data("ios".utf8)]
        let bytes = Array(certificate.utf8)
        for offset in stride(from: 0, to: bytes.count, by: 200) {
            properties["cert\(offset / 200)"] = Data(bytes[offset..<min(offset+200,bytes.count)])
        }
        publisher.setTXTRecord(NetService.data(fromTXTRecord: properties))
        publisher.publish()
        browser.delegate = self
        browser.searchForServices(ofType: "_droplink._udp.", inDomain: "local.")
    }
    func netServiceBrowser(_ browser: NetServiceBrowser, didFind service: NetService, moreComing: Bool) {
        guard service.name != own else { return }
        resolving[service.name] = service
        service.delegate = self
        service.resolve(withTimeout: 8)
    }
    func netServiceBrowser(_ browser: NetServiceBrowser, didRemove service: NetService, moreComing: Bool) {
        resolving.removeValue(forKey: service.name)
        emit([service.name, NSNull()])
    }
    func netServiceDidResolveAddress(_ sender: NetService) {
        guard let data = sender.txtRecordData() else { return }
        let record = NetService.dictionary(fromTXTRecord: data)
        func value(_ key: String) -> String? { record[key].flatMap { String(data: $0, encoding: .utf8) } }
        let cert = (0..<12).compactMap { value("cert\($0)") }.joined()
        guard !cert.isEmpty else { return }
        for address in sender.addresses ?? [] where address.count >= MemoryLayout<sockaddr_in>.size {
            var address4 = sockaddr_in()
            _ = withUnsafeMutableBytes(of: &address4) { address.copyBytes(to: $0) }
            guard Int32(address4.sin_family) == AF_INET else { continue }
            var host = [CChar](repeating: 0, count: Int(INET_ADDRSTRLEN))
            guard inet_ntop(AF_INET, &address4.sin_addr, &host, socklen_t(host.count)) != nil else { continue }
            emit([sender.name,[value("name") ?? "Nearby device",value("os") ?? "device","droplink:1/\(String(cString: host)):\(sender.port)/\(cert)"]])
            break
        }
    }
    private func emit(_ event: [Any]) {
        guard let data = try? JSONSerialization.data(withJSONObject: event), let json = String(data: data, encoding: .utf8) else { return }
        json.withCString { sendEvent($0) }
    }
}
@_cdecl("droplink_bonjour")
func startBonjour(_ name: UnsafePointer<CChar>, _ ticket: UnsafePointer<CChar>, _ port: UInt16) {
    let display = String(cString:name), cert = String(String(cString:ticket).split(separator:"/").last ?? "")
    DispatchQueue.main.async { discovery = Bonjour(name:display,certificate:cert,port:port) }
}
@_cdecl("droplink_shared_dir")
func sharedDirectory() -> UnsafeMutablePointer<CChar>? {
    guard let id = Bundle.main.bundleIdentifier, let url = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier:"group."+id) else { return nil }
    return strdup(url.appendingPathComponent("Inbox").path)
}
@_cdecl("droplink_free")
func freeString(_ string: UnsafeMutablePointer<CChar>?) { free(string) }
