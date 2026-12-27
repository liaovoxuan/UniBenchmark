# 已知问题与下一阶段计划（UB 0.1）

## 已知问题

1. **LocalAI-28M 模型生成退化**：greedy 与固定种子采样下均输出重复/退化文本，
   f16 原版同样如此，独立参考实现交叉验证确认非引擎问题。该模型能力有限
   （LocalAI 应用的流畅回答依赖知识库检索）。对跑分无影响：每 token 计算图相同，
   计时真实有效；原始输出已保留在报告 raw 中。后续可与 LocalAI 项目协商换用
   能力更强的统一小模型（需同步更新 SHA-256 与算法版本）。
2. **llama.cpp commit 不可考**：使用 Downloads 下 master 源码快照（无 .git）。
   已用源码树 SHA-256 与 ggml 版本号保证可复现；建议后续固定到带 commit 的正式 checkout。
3. **AI 温度/功耗/频率为 Unknown**：macOS powermetrics 需 root，v0.1 不采集，报告中明确标记。
4. **AI 参考常数面向常规模型**：28M 模型 Decode 极快导致 AI 分数数值很大（>10000）。
   公式公开且一致，不影响公平性；跨模型对比无意义（协议要求统一模型）。
5. **llama-cli 官方工具在本机构建失败**（WebUI 资源下载/嵌入步骤），不影响核心库；
   交叉验证改用独立参考程序完成。
6. **GPU / System 模块未实现**：注册为占位，请求返回 UB_ERR_UNSUPPORTED，绝不产生假成绩。
7. **存储随机写 IOPS 含逐次 F_FULLFSYNC**：数值（~250 IOPS）反映 APFS 真实持久化延迟，
   与不带持久化的跑分软件数值不可直接对比（协议已公开）。
8. **iCloud 占位文件**：Desktop 下 LocalAI 原始模型为 dataless 占位，已通过 brctl 拉取
   实体并复制到 assets/models/（SHA-256 校验一致）。
9. **单核 FP64 点积吞吐偏保守**：核内每 rep 有 black_box 依赖屏障，成绩反映该固定协议，
   不代表峰值 FLOPS；协议变更须递增算法版本。

## 下一阶段计划（v0.2）

1. **GPU 模块**：Metal 图形渲染 / 着色器计算 / 并行计算 / 显存带宽（macOS 先行）。
2. **System 模块**：多任务并行、CPU+RAM / CPU+GPU 协同、综合数据处理、持续负载稳定性。
3. **Windows 端**：WinUI 3 / C# + 同一 C ABI（DLL），DirectX 12 后端，存储用 FILE_FLAG_NO_BUFFERING / WRITE_THROUGH。
4. **Linux 端**：GTK4 + Rust FFI，Vulkan 后端，O_DIRECT 存储协议。
5. **AI 增强**：powermetrics 授权采集（可选）、更大统一模型选项、Metal 常驻会话减少提交开销。
6. **插件机制**：在 v0.1 契约（plugin.rs）基础上开放受权限白名单约束的动态加载。
7. **移动端**：Android（Kotlin/Compose + JNI）、iOS（SwiftUI + 静态库）、HarmonyOS（ArkTS + Native C）。
8. **成绩可比性基础设施**：算法版本迁移说明、参考常数治理流程、跨平台结果聚合校验。