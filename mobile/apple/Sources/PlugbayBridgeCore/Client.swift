import Foundation
import CryptoKit
import Security

private final class PinnedConnection: NSObject, URLSessionDelegate, URLSessionTaskDelegate, @unchecked Sendable {
    let target: PairingTarget
    init(_ target: PairingTarget) { self.target = target }
    func urlSession(_ session: URLSession, didReceive challenge: URLAuthenticationChallenge,
                    completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
        guard challenge.protectionSpace.authenticationMethod == NSURLAuthenticationMethodServerTrust,
              challenge.protectionSpace.host == target.host,
              let trust = challenge.protectionSpace.serverTrust,
              let chain = SecTrustCopyCertificateChain(trust) as? [SecCertificate], let leaf = chain.first
        else { completionHandler(.cancelAuthenticationChallenge, nil); return }
        let data = SecCertificateCopyData(leaf) as Data
        let digest = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
        guard digest == target.fingerprint else { completionHandler(.cancelAuthenticationChallenge, nil); return }
        completionHandler(.useCredential, URLCredential(trust: trust))
    }
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
    }
}

public final class CompanionClient {
    public let target: PairingTarget
    private let session: URLSession
    private var token: String?
    public init(target: PairingTarget) {
        self.target = target
        let config = URLSessionConfiguration.ephemeral
        config.waitsForConnectivity = true
        config.timeoutIntervalForRequest = 20; config.timeoutIntervalForResource = 30
        config.httpMaximumConnectionsPerHost = 1; config.httpShouldSetCookies = false
        config.urlCredentialStorage = nil; config.urlCache = nil
        session = URLSession(configuration: config, delegate: PinnedConnection(target), delegateQueue: nil)
    }
    deinit { session.invalidateAndCancel() }
    public func pair(installationID: String, name: String) async throws {
        struct Request: Encodable { let version = 1; let code: String; let installation_id: String; let name: String }
        struct Response: Decodable { let version: Int; let token: String }
        let body = try JSONEncoder().encode(Request(code: target.code, installation_id: installationID, name: name))
        let data = try await post("/v1/pair", body: body)
        let response = try JSONDecoder().decode(Response.self, from: data)
        guard response.version == 1, response.token.utf8.count == 64 else { throw BridgeError.rejected }
        token = response.token
    }
    @discardableResult public func send(_ snapshot: BridgeSnapshot) async throws -> Int64 {
        guard token != nil else { throw BridgeError.rejected }
        struct Receipt: Decodable { let version: Int; let received_at: Int64; let experimental: Bool }
        let body = try snapshot.encoded()
        guard body.count <= 2 * 1024 * 1024 else { throw BridgeError.tooManyRecords }
        let data = try await post("/v1/snapshot", body: body)
        let receipt = try JSONDecoder().decode(Receipt.self, from: data)
        guard receipt.version == 1, receipt.experimental else { throw BridgeError.rejected }
        return receipt.received_at
    }
    private func post(_ path: String, body: Data) async throws -> Data {
        var request = URLRequest(url: target.endpoint(path)); request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        if let token { request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization") }
        request.httpBody = body
        let (data, response) = try await session.data(for: request)
        guard let response = response as? HTTPURLResponse, response.statusCode == 200 else { throw BridgeError.rejected }
        return data
    }
}
