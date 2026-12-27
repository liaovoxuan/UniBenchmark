import Foundation
import CUBCore

/// Rust Core 的 Swift 封装。所有耗时调用在后台队列执行，事件回调切主线程。
final class UBEngine {
    static let shared = UBEngine()

    private var handle: OpaquePointer?
    private let queue = DispatchQueue(label: "ub.engine", qos: .userInitiated)
    /// 事件订阅（主线程回调）
    var onEvent: (([String: Any]) -> Void)?

    private init() {
        let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("UniversalBenchmark", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let dbPath = dir.appendingPathComponent("history.db").path
        handle = dbPath.withCString { ub_create($0) }
        guard handle != nil else { fatalError("ub_create failed") }
        // 校验 ABI 版本
        precondition(ub_abi_version() == 1, "UB ABI version mismatch")
        let me = Unmanaged.passUnretained(self).toOpaque()
        ub_set_event_callback(handle, { user, jsonPtr in
            guard let user, let jsonPtr else { return }
            let s = String(cString: jsonPtr)
            let engine = Unmanaged<UBEngine>.fromOpaque(user).takeUnretainedValue()
            DispatchQueue.main.async {
                if let data = s.data(using: .utf8),
                   let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                    engine.onEvent?(obj)
                }
            }
        }, me)
    }

    deinit {
        if let h = handle { ub_destroy(h) }
    }

    private func takeString(_ ptr: UnsafeMutablePointer<CChar>?) -> String? {
        guard let ptr else { return nil }
        defer { ub_free_string(ptr) }
        return String(cString: ptr)
    }

    private func lastError() -> String {
        var ptr: UnsafeMutablePointer<CChar>?
        ub_last_error(handle, &ptr)
        return takeString(ptr) ?? "unknown error"
    }

    /// 通用 JSON 调用（后台执行，主线程返回）
    private func callJSON(_ work: @escaping (OpaquePointer, inout UnsafeMutablePointer<CChar>?) -> Int32,
                          completion: @escaping (Result<Any, Error>) -> Void) {
        queue.async { [self] in
            guard let h = handle else { return }
            var ptr: UnsafeMutablePointer<CChar>?
            let rc = work(h, &ptr)
            if rc == 0, let s = takeString(ptr),
               let obj = try? JSONSerialization.jsonObject(with: s.data(using: .utf8)!) {
                DispatchQueue.main.async { completion(.success(obj)) }
            } else {
                let msg = lastError()
                DispatchQueue.main.async {
                    completion(.failure(NSError(domain: "UB", code: Int(rc),
                        userInfo: [NSLocalizedDescriptionKey: msg])))
                }
            }
        }
    }

    func deviceInfo(completion: @escaping (Result<[String: Any], Error>) -> Void) {
        callJSON({ h, out in ub_get_device_info(h, &out) }) { r in
            completion(r.map { $0 as! [String: Any] })
        }
    }

    func start(request: [String: Any], completion: @escaping (Result<UInt64, Error>) -> Void) {
        queue.async { [self] in
            guard let h = handle else { return }
            let data = try! JSONSerialization.data(withJSONObject: request)
            let json = String(data: data, encoding: .utf8)!
            var runID: UInt64 = 0
            let rc = json.withCString { ub_start(h, $0, &runID) }
            if rc == 0 {
                DispatchQueue.main.async { completion(.success(runID)) }
            } else {
                let msg = lastError()
                DispatchQueue.main.async {
                    completion(.failure(NSError(domain: "UB", code: Int(rc),
                        userInfo: [NSLocalizedDescriptionKey: msg])))
                }
            }
        }
    }

    func cancel(runID: UInt64) {
        queue.async { [self] in _ = ub_cancel(handle, runID) }
    }

    func result(runID: UInt64, completion: @escaping (Result<[String: Any], Error>) -> Void) {
        callJSON({ h, out in ub_get_result(h, runID, &out) }) { r in
            completion(r.map { $0 as! [String: Any] })
        }
    }

    func history(limit: Int = 100, completion: @escaping (Result<[[String: Any]], Error>) -> Void) {
        callJSON({ h, out in ub_list_history(h, Int32(limit), &out) }) { r in
            completion(r.map { ($0 as! [String: Any])["runs"] as! [[String: Any]] })
        }
    }

    func export(runID: UInt64, path: String, format: String, completion: @escaping (Error?) -> Void) {
        queue.async { [self] in
            let rc = path.withCString { p in format.withCString { f in
                ub_export_report(handle, runID, p, f)
            } }
            let err: Error? = rc == 0 ? nil : NSError(domain: "UB", code: Int(rc),
                userInfo: [NSLocalizedDescriptionKey: lastError()])
            DispatchQueue.main.async { completion(err) }
        }
    }

    /// 内置模型路径（.app Resources 或仓库 assets）
    static var bundledModelPath: String? {
        if let p = Bundle.main.path(forResource: "localai-pro-birthday-q4_k_m", ofType: "gguf") {
            return p
        }
        // 开发模式：仓库 assets/models
        let dev = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("assets/models/localai-pro-birthday-q4_k_m.gguf").path
        return FileManager.default.fileExists(atPath: dev) ? dev : nil
    }

    static let modelSHA256 = "f84112155ccfadb50e9a2cd06efb4a91e4bca6e8f2062352fb186967864ca77c"
}