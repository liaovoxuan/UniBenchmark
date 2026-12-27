import SwiftUI

@main
struct UniversalBenchmarkApp: App {
    @StateObject private var model = AppModel()

    var body: some Scene {
        WindowGroup("UniBenchmark") {
            ContentView()
                .environmentObject(model)
                .frame(minWidth: 860, minHeight: 600)
        }
        .windowStyle(.titleBar)
        .defaultSize(width: 1000, height: 700)
    }
}

struct ContentView: View {
    @EnvironmentObject var model: AppModel

    var body: some View {
        NavigationSplitView {
            List(AppModel.SidebarItem.allCases, selection: $model.selection) { item in
                Label(item.rawValue, systemImage: item.icon)
                    .tag(item)
            }
            .navigationSplitViewColumnWidth(min: 150, ideal: 170)
            .safeAreaInset(edge: .bottom) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("UniBenchmark 0.1")
                        .font(.caption2).foregroundStyle(.secondary)
                    Text("UB-FFI-1 · 算法 v1")
                        .font(.caption2).foregroundStyle(.tertiary)
                }
                .padding(10)
            }
        } detail: {
            switch model.selection {
            case .run: RunView()
            case .history: HistoryView()
            case .device: DeviceView()
            case .about: AboutView()
            }
        }
        .alert("错误", isPresented: .init(
            get: { model.errorMessage != nil },
            set: { if !$0 { model.errorMessage = nil } })) {
            Button("好", role: .cancel) {}
        } message: {
            Text(model.errorMessage ?? "")
        }
    }
}

struct RunView: View {
    @EnvironmentObject var model: AppModel

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                configSection
                controlSection
                if model.isRunning || !model.liveTests.isEmpty { progressSection }
                if let res = model.result { ResultView(result: res) }
            }
            .padding(20)
        }
        .navigationTitle("跑分")
    }

    private var configSection: some View {
        GroupBox("测试配置") {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 16) {
                    Picker("协议", selection: $model.protocolMode) {
                        Text("UBP-1.0").tag("UBP-1.0")
                        Text("Legacy 0.1").tag("legacy-0.1")
                    }
                    .pickerStyle(.segmented).frame(width: 220)
                    .disabled(model.isRunning)
                    Text(model.protocolMode == "UBP-1.0" ? "UBS-1.0 评分 · 5/3 次重复测量" : "旧评分体系（历史兼容）")
                        .font(.caption).foregroundStyle(.secondary)
                }
                HStack(spacing: 18) {
                    Toggle("CPU", isOn: $model.runCPU)
                    Toggle("内存", isOn: $model.runMemory)
                    Toggle("存储", isOn: $model.runStorage)
                    Toggle("AI", isOn: $model.runAI)
                }
                .toggleStyle(.checkbox)
                .disabled(model.isRunning)

                if model.runStorage {
                    HStack {
                        Text("存储测试文件大小")
                        Slider(value: $model.storageSizeMB, in: 64...1024, step: 64)
                            .frame(maxWidth: 240)
                        Text("\(Int(model.storageSizeMB)) MB").monospacedDigit()
                    }.disabled(model.isRunning)
                }
                if model.runAI {
                    Divider()
                    HStack(spacing: 16) {
                        Picker("AI 后端", selection: $model.aiBackend) {
                            Text("CPU").tag("cpu")
                            Text("Metal").tag("metal")
                        }
                        .pickerStyle(.segmented).frame(width: 160)
                        HStack {
                            Text("线程")
                            Slider(value: $model.aiThreads, in: 1...10, step: 1).frame(width: 120)
                            Text("\(Int(model.aiThreads))").monospacedDigit()
                        }
                        HStack {
                            Text("持续负载")
                            Slider(value: $model.aiSustainedSecs, in: 10...300, step: 10).frame(width: 120)
                            Text("\(Int(model.aiSustainedSecs))s").monospacedDigit()
                        }
                    }.disabled(model.isRunning)
                    HStack {
                        Image(systemName: "brain")
                        Text(model.modelPath != nil ? "测试用模型" : "未找到模型")
                            .font(.caption)
                        Spacer()
                        Button("选择模型…") { pickModel() }
                            .font(.caption)
                    }
                    .foregroundStyle(.secondary)
                }
            }
            .padding(6)
        }
    }

    private func pickModel() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.init(filenameExtension: "gguf") ?? .data]
        panel.begin { resp in
            if resp == .OK, let url = panel.url { model.customModelPath = url.path }
        }
    }

    private var controlSection: some View {
        HStack(spacing: 12) {
            if model.isRunning {
                Button(role: .destructive) { model.cancel() } label: {
                    Label("取消测试", systemImage: "stop.circle")
                }
            } else {
                Button { model.start() } label: {
                    Label("开始测试", systemImage: "play.circle.fill")
                        .font(.title3)
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.large)
            }
            Text(model.statusText).foregroundStyle(.secondary)
            Spacer()
        }
    }

    private var progressSection: some View {
        GroupBox {
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    ProgressView(value: model.progress)
                    Text("\(Int(model.progress * 100))%")
                        .monospacedDigit().frame(width: 44)
                }
                if model.isRunning {
                    Text("\(model.currentModule) / \(model.currentTest)")
                        .font(.caption).foregroundStyle(.secondary)
                }
                if !model.liveTests.isEmpty {
                    Divider()
                    ForEach(model.liveTests) { t in
                        HStack {
                            Text(t.module).font(.caption).foregroundStyle(.secondary).frame(width: 60, alignment: .leading)
                            Text(t.test).font(.callout)
                            Spacer()
                            Text(String(format: "%.2f %@", t.value, t.unit))
                                .monospacedDigit().foregroundStyle(.secondary)
                            Text(String(format: "%.0f", t.score))
                                .bold().monospacedDigit().frame(width: 70, alignment: .trailing)
                        }
                    }
                }
            }
            .padding(6)
        }
    }
}

import AppKit