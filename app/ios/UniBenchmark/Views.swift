import SwiftUI

@main
struct UniBenchmarkApp: App {
    @StateObject private var engine = Engine.shared
    var body: some Scene {
        WindowGroup { RootView().environmentObject(engine) }
    }
}

struct RootView: View {
    @EnvironmentObject var engine: Engine
    var body: some View {
        TabView {
            HomeView().tabItem { Label("首页", systemImage: "house") }
            DeviceView().tabItem { Label("设备", systemImage: "cpu") }
            RunView().tabItem { Label("跑分", systemImage: "speedometer") }
            ResultsView().tabItem { Label("结果", systemImage: "chart.bar") }
            HistoryView().tabItem { Label("历史", systemImage: "clock") }
            AiView().tabItem { Label("AI", systemImage: "brain") }
            SettingsView().tabItem { Label("设置", systemImage: "gear") }
        }
    }
}

struct HomeView: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("UniBenchmark").font(.largeTitle).bold()
            Text("统一基准协议 UBP-1.0 · 评分 UBS-1.0 · 参考设备 Apple M4")
            Text("SwiftUI 原生 · Rust 核心 · C ABI · 真实计算 · 原始数据完整保留")
                .font(.callout).foregroundStyle(.secondary)
            Text("iOS 沙盒存储测试为独立配置，不与桌面 I/O 语义混合排名。")
                .font(.caption).foregroundStyle(.orange)
            Spacer()
        }.padding()
    }
}

struct DeviceView: View {
    @EnvironmentObject var engine: Engine
    var body: some View {
        List {
            ForEach(engine.device.keys.sorted(), id: \.self) { k in
                HStack { Text(k).font(.caption); Spacer()
                    Text("\(engine.device[k] ?? "Unknown")").font(.caption).multilineTextAlignment(.trailing) }
            }
        }.navigationTitle("设备信息")
    }
}

struct RunView: View {
    @EnvironmentObject var engine: Engine
    @State private var cpu = true
    @State private var mem = true
    @State private var sto = true
    @State private var ai = true
    @State private var backend = "cpu"
    @State private var threads = 4.0
    @State private var sustained = 30.0
    var body: some View {
        Form {
            Section("模块") {
                Toggle("CPU", isOn: $cpu); Toggle("内存", isOn: $mem)
                Toggle("存储", isOn: $sto); Toggle("AI", isOn: $ai)
            }
            Section("AI") {
                Picker("后端", selection: $backend) { Text("CPU").tag("cpu"); Text("Metal").tag("metal") }
                HStack { Text("线程"); Slider(value: $threads, in: 1...8, step: 1); Text("\(Int(threads))") }
                HStack { Text("持续(s)"); Slider(value: $sustained, in: 10...120, step: 10); Text("\(Int(sustained))") }
            }
            Section {
                Button(engine.isRunning ? "测试中…" : "开始测试") {
                    engine.start(cpu: cpu, mem: mem, sto: sto, ai: ai,
                                 backend: backend, threads: Int(threads), sustained: Int(sustained))
                }.disabled(engine.isRunning)
                Button("取消") { engine.cancel() }.disabled(!engine.isRunning)
                ProgressView(value: engine.progress)
                Text("\(engine.currentTest) · \(engine.statusText)").font(.caption)
            }
        }.navigationTitle("跑分")
    }
}

struct ResultsView: View {
    @EnvironmentObject var engine: Engine
    var body: some View {
        List {
            if let r = engine.lastResult {
                let scores = r["scores"] as? [String: Any]
                let overall = scores?["overall_v1"] ?? scores?["total"]
                Section("总分") { Text("\(overall ?? "—")").font(.system(size: 36, weight: .bold)) }
                Section("模块") {
                    if let mods = r["modules"] as? [[String: Any]] {
                        ForEach(mods.indices, id: \.self) { i in
                            let m = mods[i]
                            HStack { Text(m["id"] as? String ?? ""); Spacer(); Text("\(m["score"] ?? "—")") }
                        }
                    }
                }
            } else { Text("暂无结果") }
        }.navigationTitle("结果")
    }
}

struct HistoryView: View {
    @EnvironmentObject var engine: Engine
    var body: some View {
        List(engine.history.indices, id: \.self) { i in
            let h = engine.history[i]
            Button { engine.loadResult(UInt64(h["run_id"] as? Int ?? 0)) } label: {
                HStack { Text("#\(h["run_id"] ?? "")"); Spacer()
                    Text(h["status"] as? String ?? ""); Text("\(h["total_score"] ?? "—")") }
            }
        }.navigationTitle("历史")
    }
}

struct AiView: View {
    @EnvironmentObject var engine: Engine
    var body: some View {
        List {
            if let r = engine.lastResult, let mods = r["modules"] as? [[String: Any]],
               let ai = mods.first(where: { $0["id"] as? String == "ai" }) {
                let ex = ai["extra"] as? [String: Any]
                Section("模型") {
                    Text(ex?["model_desc"] as? String ?? "").font(.caption)
                    Text("SHA \(String((ex?["model_sha256"] as? String ?? "").prefix(16)))…").font(.caption)
                    Text("Micro-Model 测试档（28M）").font(.caption).foregroundStyle(.orange)
                }
                Section("指标") {
                    if let tests = ai["tests"] as? [[String: Any]] {
                        ForEach(tests.indices, id: \.self) { i in
                            let t = tests[i]
                            HStack { Text(t["id"] as? String ?? ""); Spacer()
                                Text("\(t["value"] ?? "") \(t["unit"] as? String ?? "") → \(t["score"] ?? "—")").font(.caption) }
                        }
                    }
                }
            } else { Text("暂无 AI 结果") }
        }.navigationTitle("AI 详情")
    }
}

struct SettingsView: View {
    @EnvironmentObject var engine: Engine
    var body: some View {
        List {
            Section("模型") { Text(engine.modelPath ?? "未找到").font(.caption) }
            Section("协议") { Text("UBP-1.0 / UBS-1.0（固定）") }
            Section("排行榜") { Text("统一 JSON 报告，未来接入需用户主动授权。").font(.caption) }
            Section("沙盒") { Text("模型与历史均在应用 Documents 目录；无额外权限。").font(.caption) }
        }.navigationTitle("设置")
    }
}