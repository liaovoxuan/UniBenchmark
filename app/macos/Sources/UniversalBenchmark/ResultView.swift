import SwiftUI

/// 结果展示：总分、模块分、逐项测试、AI 子分、警告
struct ResultView: View {
    let result: [String: Any]
    @EnvironmentObject var model: AppModel

    private var scores: [String: Any] { result["scores"] as? [String: Any] ?? [:] }
    private var moduleScores: [String: Any] { scores["modules"] as? [String: Any] ?? [:] }
    private var modules: [[String: Any]] { result["modules"] as? [[String: Any]] ?? [] }
    private var warnings: [String] { result["warnings"] as? [String] ?? [] }

    var body: some View {
        GroupBox("测试成绩") {
            VStack(alignment: .leading, spacing: 12) {
                HStack(alignment: .firstTextBaseline, spacing: 20) {
                    VStack(alignment: .leading) {
                        Text(scores["overall_v1"] != nil && !(scores["overall_v1"] is NSNull) ? "Overall v1" : "总分（Legacy）")
                            .font(.caption).foregroundStyle(.secondary)
                        Text(scoreText(scores["overall_v1"] is NSNull || scores["overall_v1"] == nil ? scores["total"] : scores["overall_v1"]))
                            .font(.system(size: 40, weight: .bold, design: .rounded))
                            .foregroundStyle(Color.accentColor)
                    }
                    ForEach(moduleOrder, id: \.self) { key in
                        if let v = moduleScores[key] {
                            VStack(alignment: .leading) {
                                Text(displayName(key)).font(.caption).foregroundStyle(.secondary)
                                Text(scoreText(v)).font(.title2).bold().monospacedDigit()
                            }
                        }
                    }
                    Spacer()
                    Menu {
                        Button("导出 JSON 报告") { model.exportReport(format: "json") }
                        Button("导出 HTML 报告") { model.exportReport(format: "html") }
                    } label: {
                        Label("导出报告", systemImage: "square.and.arrow.up")
                    }
                    .menuStyle(.borderlessButton)
                    .fixedSize()
                }

                if let ai = moduleScores["ai_detail"] as? [String: Any] {
                    HStack(spacing: 14) {
                        ForEach(["latency", "generation", "multiturn", "stability"], id: \.self) { k in
                            VStack(alignment: .leading) {
                                Text(aiName(k)).font(.caption2).foregroundStyle(.secondary)
                                Text(scoreText(ai[k])).font(.callout).monospacedDigit()
                            }
                        }
                    }
                    .padding(8)
                    .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 8))
                }

                Divider()
                ForEach(modules.indices, id: \.self) { i in
                    moduleSection(modules[i])
                }

                if !warnings.isEmpty {
                    Divider()
                    ForEach(warnings, id: \.self) { w in
                        Label(w, systemImage: "exclamationmark.triangle")
                            .font(.caption).foregroundStyle(.orange)
                    }
                }
                Text("run #\((result["run_id"] as? NSNumber)?.stringValue ?? "?") · \(result["started_at"] as? String ?? "") · \(result["protocol_id"] as? String ?? "legacy-0.1") / \(result["score_schema_id"] as? String ?? "legacy-0.1") · 算法 v\((result["algo_version"] as? NSNumber)?.stringValue ?? "?")")
                    .font(.caption2).foregroundStyle(.tertiary)
            }
            .padding(6)
        }
    }

    private var moduleOrder: [String] {
        let keys = moduleScores.keys.filter { $0 != "ai_detail" }
        let order = ["cpu", "memory", "storage", "ai", "ai_accel_metal", "ai_accel_vulkan", "ai_accel_dx12"]
        return order.filter { keys.contains($0) } + keys.filter { !order.contains($0) }.sorted()
    }

    private func displayName(_ k: String) -> String {
        switch k {
        case "cpu": return "CPU"
        case "memory": return "内存"
        case "storage": return "存储"
        case "ai": return "AI"
        case "ai_accel_metal": return "AI·Metal"
        default: return k
        }
    }

    private func aiName(_ k: String) -> String {
        switch k {
        case "latency": return "AI 延迟"
        case "generation": return "AI 生成"
        case "multiturn": return "AI 多轮"
        case "stability": return "AI 稳定"
        default: return k
        }
    }

    private func scoreText(_ v: Any?) -> String {
        if let n = v as? NSNumber { return String(format: "%.0f", n.doubleValue) }
        return "—"
    }

    @ViewBuilder
    private func moduleSection(_ m: [String: Any]) -> some View {
        let id = m["id"] as? String ?? "?"
        let tests = m["tests"] as? [[String: Any]] ?? []
        let status = m["status"] as? String ?? ""
        DisclosureGroup {
            ForEach(tests.indices, id: \.self) { i in
                let t = tests[i]
                HStack {
                    Text(t["id"] as? String ?? "").font(.callout)
                    Spacer()
                    Text(String(format: "%.3f %@", (t["value"] as? NSNumber)?.doubleValue ?? 0,
                                t["unit"] as? String ?? ""))
                        .font(.callout).monospacedDigit().foregroundStyle(.secondary)
                    Text(scoreText(t["score"])).bold().monospacedDigit().frame(width: 76, alignment: .trailing)
                }
            }
            if let extra = m["extra"] as? [String: Any], id == "ai" {
                VStack(alignment: .leading, spacing: 2) {
                    Text("模型：测试用模型").font(.caption2)
                    if let sha = extra["model_sha256"] as? String { Text("SHA-256：\(sha.prefix(16))…").font(.caption2) }
                    if let b = extra["backend"] as? String { Text("后端：\(b) · 线程 \((extra["threads"] as? NSNumber)?.stringValue ?? "?") · ctx \((extra["n_ctx"] as? NSNumber)?.stringValue ?? "?")").font(.caption2) }
                }
                .foregroundStyle(.tertiary)
                .padding(.top, 4)
            }
        } label: {
            HStack {
                Text(displayName(id)).bold()
                if status != "completed" {
                    Text(status).font(.caption).foregroundStyle(.orange)
                }
                Spacer()
                Text(scoreText(m["score"])).monospacedDigit().foregroundStyle(.secondary)
            }
        }
    }
}

struct HistoryView: View {
    @EnvironmentObject var model: AppModel

    var body: some View {
        Group {
            if model.history.isEmpty {
                ContentUnavailableView("暂无历史记录", systemImage: "clock",
                    description: Text("完成一次跑分后成绩会保存在这里（SQLite 离线存储）"))
            } else {
                List(model.history.indices, id: \.self) { i in
                    let h = model.history[i]
                    let rid = (h["run_id"] as? NSNumber)?.uint64Value ?? 0
                    Button { model.loadHistoryResult(runID: rid) } label: {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text("Run #\(rid)").bold()
                                Text(h["started_at"] as? String ?? "").font(.caption).foregroundStyle(.secondary)
                            }
                            Spacer()
                            Text(h["protocol_id"] as? String ?? "legacy-0.1")
                                .font(.caption2).padding(.horizontal, 6).padding(.vertical, 2)
                                .background(Color.blue.opacity(0.1), in: Capsule())
                            statusBadge(h["status"] as? String ?? "")
                            Text(String(format: "%.0f", (h["total_score"] as? NSNumber)?.doubleValue ?? 0))
                                .font(.title3).monospacedDigit().bold()
                                .frame(width: 80, alignment: .trailing)
                        }
                        .padding(.vertical, 4)
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .navigationTitle("历史成绩")
        .toolbar {
            Button { model.refreshHistory() } label: { Image(systemName: "arrow.clockwise") }
        }
    }

    private func statusBadge(_ s: String) -> some View {
        Text(s == "completed" ? "完成" : s == "cancelled" ? "已取消" : s)
            .font(.caption2)
            .padding(.horizontal, 6).padding(.vertical, 2)
            .background(s == "completed" ? Color.green.opacity(0.15) : Color.orange.opacity(0.15),
                        in: Capsule())
    }
}

struct DeviceView: View {
    @EnvironmentObject var model: AppModel

    private var rows: [(String, String)] {
        let d = model.device
        func s(_ k: String) -> String {
            if let v = d[k] as? String { return v }
            if let n = d[k] as? NSNumber { return n.stringValue }
            if let b = d[k] as? Bool { return b ? "是" : "否" }
            return "Unknown"
        }
        var ram = "Unknown"
        if let b = d["ram_bytes"] as? NSNumber {
            ram = String(format: "%.0f GiB", b.doubleValue / 1073741824)
        }
        return [
            ("CPU", s("cpu_model")),
            ("架构", s("cpu_arch") + "（进程 " + s("process_arch") + "）"),
            ("核心", "\(s("cpu_cores_total"))（性能核 \(s("cpu_cores_performance")) / 能效核 \(s("cpu_cores_efficiency"))）"),
            ("GPU", s("gpu_model") + " · " + s("gpu_cores") + " 核"),
            ("内存", ram),
            ("存储", s("storage_model")),
            ("系统", s("os") + " " + s("os_version")),
            ("运行环境", s("virtualization") + (d["translated"] as? Bool == true ? "（Rosetta 转译）" : "")),
            ("检测时间", s("detected_at")),
        ]
    }

    var body: some View {
        Form {
            ForEach(rows, id: \.0) { r in
                LabeledContent(r.0, value: r.1)
            }
            Section {
                Text("无法可靠获取的字段标记为 Unknown，不做猜测。物理机 / 虚拟机 / 兼容层自动区分。")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
        .navigationTitle("设备信息")
        .toolbar {
            Button { model.refreshDevice() } label: { Image(systemName: "arrow.clockwise") }
        }
    }
}

struct AboutView: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("UniBenchmark").font(.largeTitle).bold()
            Text("版本 0.1 · UB-FFI-1 · 算法版本 1").foregroundStyle(.secondary)
            Divider()
            Group {
                Text("统一测试算法与计分规则，跨平台成绩可比。").bold()
                Text("• Rust 核心引擎 + 原生 SwiftUI 界面\n• CPU / 内存 / 存储 / AI 四大模块（GPU、System 规划中）\n• AI：LocalAI-Pro-Birthday-28M 统一模型 + 优化版 llama.cpp（CPU / Metal）\n• SQLite 离线历史 · JSON / HTML 报告导出\n• 计分公式公开：吞吐 1000×v/ref，延迟 1000×ref/v，模块分为几何平均")
                Text("公平性：固定 Prompt、greedy 采样、固定目标 Token 数、固定预热策略、模型 SHA-256 校验、完整原始数据保留。不同后端（CPU / Metal）成绩分开记录，不混合排名。")
                    .font(.callout).foregroundStyle(.secondary)
            }
            Spacer()
        }
        .padding(24)
        .frame(maxWidth: .infinity, alignment: .leading)
        .navigationTitle("关于")
    }
}