import Foundation
import SwiftUI

/// 应用状态：运行控制、进度、结果、历史
@MainActor
final class AppModel: ObservableObject {
    // 运行选项
    @Published var runCPU = true
    @Published var runMemory = true
    @Published var runStorage = true
    @Published var runAI = true
    @Published var protocolMode = "UBP-1.0"   // UBP-1.0 | legacy-0.1
    @Published var aiBackend = "cpu"          // cpu | metal
    @Published var aiThreads = 4.0
    @Published var aiSustainedSecs = 60.0
    @Published var storageSizeMB = 256.0
    @Published var customModelPath: String?

    // 运行状态
    @Published var isRunning = false
    @Published var runID: UInt64 = 0
    @Published var progress: Double = 0
    @Published var currentModule = ""
    @Published var currentTest = ""
    @Published var liveTests: [LiveTest] = []
    @Published var statusText = "就绪"
    @Published var errorMessage: String?

    // 结果 / 历史 / 设备
    @Published var result: [String: Any]?
    @Published var history: [[String: Any]] = []
    @Published var device: [String: Any] = [:]
    @Published var selection: SidebarItem = .run

    enum SidebarItem: String, CaseIterable, Identifiable {
        case run = "跑分", history = "历史", device = "设备", about = "关于"
        var id: String { rawValue }
        var icon: String {
            switch self {
            case .run: return "speedometer"
            case .history: return "clock.arrow.circlepath"
            case .device: return "cpu"
            case .about: return "info.circle"
            }
        }
    }

    struct LiveTest: Identifiable {
        let id = UUID()
        let module: String
        let test: String
        let value: Double
        let unit: String
        let score: Double
    }

    private let engine = UBEngine.shared

    init() {
        engine.onEvent = { [weak self] ev in
            Task { @MainActor in self?.handle(event: ev) }
        }
        refreshDevice()
        refreshHistory()
    }

    func refreshDevice() {
        engine.deviceInfo { [weak self] r in
            if case .success(let d) = r { self?.device = d }
        }
    }

    func refreshHistory() {
        engine.history { [weak self] r in
            if case .success(let h) = r { self?.history = h }
        }
    }

    var modelPath: String? { customModelPath ?? UBEngine.bundledModelPath }

    func start() {
        guard !isRunning else { return }
        var modules: [String] = []
        if runCPU { modules.append("cpu") }
        if runMemory { modules.append("memory") }
        if runStorage { modules.append("storage") }
        if runAI { modules.append("ai") }
        guard !modules.isEmpty else { errorMessage = "请至少选择一个测试模块"; return }

        var req: [String: Any] = ["modules": modules]
        if protocolMode == "UBP-1.0" { req["protocol"] = "UBP-1.0" }
        if runStorage {
            req["storage"] = ["test_size_mb": Int(storageSizeMB)]
        }
        if runAI {
            guard let mp = modelPath else {
                errorMessage = "未找到 LocalAI 模型文件（可将 gguf 放入应用 Resources 或手动选择）"
                return
            }
            req["ai"] = [
                "model_path": mp,
                "expected_sha256": UBEngine.modelSHA256,
                "backend": aiBackend,
                "threads": Int(aiThreads),
                "scenarios": ["single", "multi", "longctx", "sustained"],
                "sustained_secs": Int(aiSustainedSecs),
            ] as [String: Any]
        }

        liveTests = []
        result = nil
        errorMessage = nil
        progress = 0
        statusText = "启动中…"
        engine.start(request: req) { [weak self] r in
            switch r {
            case .success(let id):
                self?.runID = id
                self?.isRunning = true
                self?.statusText = "测试进行中"
            case .failure(let e):
                self?.errorMessage = e.localizedDescription
                self?.statusText = "启动失败"
            }
        }
    }

    func cancel() {
        guard isRunning else { return }
        statusText = "取消中…"
        engine.cancel(runID: runID)
    }

    private func handle(event ev: [String: Any]) {
        let type = ev["type"] as? String ?? ""
        switch type {
        case "progress":
            progress = ev["progress"] as? Double ?? progress
            currentModule = ev["module"] as? String ?? ""
            currentTest = ev["test"] as? String ?? ""
        case "test_done":
            liveTests.append(LiveTest(
                module: ev["module"] as? String ?? "",
                test: ev["test"] as? String ?? "",
                value: ev["value"] as? Double ?? 0,
                unit: ev["unit"] as? String ?? "",
                score: ev["score"] as? Double ?? 0))
        case "warning":
            break // 警告保留在结果 JSON 中
        case "error":
            errorMessage = ev["message"] as? String
        case "run_done":
            isRunning = false
            let status = ev["status"] as? String ?? ""
            statusText = status == "completed" ? "测试完成" :
                status == "cancelled" ? "已取消" : "完成（含错误）"
            progress = status == "completed" ? 1 : progress
            let rid = (ev["run_id"] as? NSNumber)?.uint64Value ?? runID
            engine.result(runID: rid) { [weak self] r in
                if case .success(let res) = r { self?.result = res }
                self?.refreshHistory()
            }
        default: break
        }
    }

    func loadHistoryResult(runID: UInt64) {
        engine.result(runID: runID) { [weak self] r in
            if case .success(let res) = r {
                self?.result = res
                self?.selection = .run
            }
        }
    }

    func exportReport(format: String) {
        guard let res = result,
              let rid = (res["run_id"] as? NSNumber)?.uint64Value else { return }
        let panel = NSSavePanel()
        panel.nameFieldStringValue = "UniBenchmark-\(rid).\(format)"
        panel.allowedContentTypes = format == "json" ? [.json] : [.html]
        panel.begin { [weak self] resp in
            guard resp == .OK, let url = panel.url else { return }
            self?.engine.export(runID: rid, path: url.path, format: format) { err in
                if let err { self?.errorMessage = err.localizedDescription }
            }
        }
    }
}

import AppKit