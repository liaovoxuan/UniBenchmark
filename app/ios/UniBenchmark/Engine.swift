import Foundation

/// Rust Core 的 iOS Swift 封装（C ABI v1）。轮询式进度，后台执行。
final class Engine: ObservableObject {
    static let shared = Engine()
    private var h: OpaquePointer?
    @Published var device: [String: Any] = [:]
    @Published var history: [[String: Any]] = []
    @Published var lastResult: [String: Any]?
    @Published var isRunning = false
    @Published var progress: Double = 0
    @Published var currentTest = ""
    @Published var statusText = "就绪"
    @Published var liveTests: [(String, String, Double, String)] = []
    private var runId: UInt64 = 0
    private var pollTask: Task<Void, Never>?

    var modelPath: String? {
        let docs = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
        let dst = docs.appendingPathComponent("localai-pro-birthday-q4_k_m.gguf")
        if FileManager.default.fileExists(atPath: dst.path) { return dst.path }
        if let src = Bundle.main.url(forResource: "localai-pro-birthday-q4_k_m", withExtension: "gguf") {
            try? FileManager.default.copyItem(at: src, to: dst)
            return dst.path
        }
        return nil
    }
    let modelSHA = "f84112155ccfadb50e9a2cd06efb4a91e4bca6e8f2062352fb186967864ca77c"

    private init() {
        let docs = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
        let db = docs.appendingPathComponent("history.db").path
        h = db.withCString { ub_create($0) }
        refreshDevice()
        refreshHistory()
    }

    private func take(_ p: UnsafeMutablePointer<CChar>?) -> String? {
        guard let p else { return nil }
        defer { ub_free_string(p) }
        return String(cString: p)
    }
    private func json(_ s: String?) -> Any? {
        guard let s, let d = s.data(using: .utf8) else { return nil }
        return try? JSONSerialization.jsonObject(with: d)
    }

    func refreshDevice() {
        DispatchQueue.global().async { [self] in
            var p: UnsafeMutablePointer<CChar>?
            ub_get_device_info(h, &p)
            let o = json(take(p)) as? [String: Any] ?? [:]
            DispatchQueue.main.async { self.device = o }
        }
    }
    func refreshHistory() {
        DispatchQueue.global().async { [self] in
            var p: UnsafeMutablePointer<CChar>?
            ub_list_history(h, 50, &p)
            let o = json(take(p)) as? [String: Any]
            let runs = o?["runs"] as? [[String: Any]] ?? []
            DispatchQueue.main.async { self.history = runs }
        }
    }

    func start(cpu: Bool, mem: Bool, sto: Bool, ai: Bool, backend: String, threads: Int, sustained: Int) {
        guard !isRunning else { return }
        var modules: [String] = []
        if cpu { modules.append("cpu") }; if mem { modules.append("memory") }
        if sto { modules.append("storage") }; if ai { modules.append("ai") }
        var req: [String: Any] = ["modules": modules, "protocol": "UBP-1.0"]
        if ai, let mp = modelPath {
            req["ai"] = ["model_path": mp, "expected_sha256": modelSHA,
                         "backend": backend, "threads": threads, "sustained_secs": sustained]
        }
        let data = try! JSONSerialization.data(withJSONObject: req)
        let str = String(data: data, encoding: .utf8)!
        liveTests = []; progress = 0; statusText = "测试进行中"; isRunning = true
        DispatchQueue.global().async { [self] in
            var id: UInt64 = 0
            let rc = str.withCString { ub_start(h, $0, &id) }
            DispatchQueue.main.async {
                if rc != 0 { self.isRunning = false; self.statusText = "启动失败 rc=\(rc)"; return }
                self.runId = id
                self.poll()
            }
        }
    }

    private func poll() {
        pollTask = Task { [weak self] in
            guard let self else { return }
            while !Task.isCancelled {
                var p: UnsafeMutablePointer<CChar>?
                ub_get_progress(self.h, self.runId, &p)
                let o = self.json(self.take(p)) as? [String: Any]
                let status = o?["status"] as? String ?? "running"
                await MainActor.run {
                    self.progress = o?["progress"] as? Double ?? self.progress
                    self.currentTest = "\(o?["module"] ?? "") / \(o?["test"] ?? "")"
                }
                if status != "running" {
                    var rp: UnsafeMutablePointer<CChar>?
                    ub_get_result(self.h, self.runId, &rp)
                    let res = self.json(self.take(rp)) as? [String: Any]
                    await MainActor.run {
                        self.isRunning = false
                        self.statusText = status == "completed" ? "测试完成" : status
                        self.lastResult = res
                        self.refreshHistory()
                    }
                    break
                }
                try? await Task.sleep(nanoseconds: 250_000_000)
            }
        }
    }

    func cancel() { ub_cancel(h, runId) }

    func loadResult(_ id: UInt64) {
        DispatchQueue.global().async { [self] in
            var p: UnsafeMutablePointer<CChar>?
            ub_get_result(h, id, &p)
            let res = json(take(p)) as? [String: Any]
            DispatchQueue.main.async { self.lastResult = res }
        }
    }

    func exportReport(format: String) -> URL? {
        guard let res = lastResult, let id = res["run_id"] as? NSNumber else { return nil }
        let docs = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
        let url = docs.appendingPathComponent("UniBenchmark-\(id).\(format)")
        let rc = url.path.withCString { p in format.withCString { f in
            ub_export_report(h, id.uint64Value, p, f)
        } }
        return rc == 0 ? url : nil
    }
}