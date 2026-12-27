# UBP-1.0 兼容性与已知问题说明

## 历史数据兼容

- 0.1 的全部历史成绩（含 run #1 = 1565.5）**原样保留**，未重算、未覆盖。
  旧记录反序列化时自动标记 `protocol_id/score_schema_id = "legacy-0.1"`（serde 默认值）。
- 应用历史页为每条记录显示协议标签；Legacy 与 UBP-1.0 成绩数值不可互比（见 SCORE_COMPARISON.md）。
- 应用中「协议」选择器默认 UBP-1.0；切到 Legacy 0.1 可复现旧评分路径（v1 代码未改动）。

## 排行榜兼容

- Legacy 与 UBS-1.0 永远不同组。
- UBS-1.0 内：AI-CPU 与 AI-Metal 分组独立；Overall v1 仅对 AI-CPU 有效，
  Metal 运行 `overall_v1=null` 并注明原因。
- 参考基准 UB-REF-M4-v1 已冻结：SHA-256 `d84f44604628e5081353c983715c9d97773a04b257986916b80752609662eda8`
  （manifest 见 assets/reference/）。修改参考数据必须新 profile id + 新评分版本。

## 已知问题

1. **Micro-Model 档位**：28M 模型输出退化（greedy/采样均如此，f16 对照确认），
   已标记 Micro-Model 测试档；成绩只反映该模型推理性能，不代表大模型能力。
2. **llama.cpp commit**：源码快照无 .git，commit=unknown，以源码树 SHA-256 保证复现。
3. **温度/功耗/频率**：powermetrics 需 root，标记 Unknown 并记录警告。
4. **AI prefill 组件来源**：longctx 全档位合并中位数（协议公开固定）；
   与 single 短 prompt 的 prefill 不同源，跨版本比较须注意。
5. **Storage 普通随机写**：no-cache + 末尾一次持久化；与逐次 F_FULLFSYNC 的
   Durable Write（独立记录）语义不同，二者不可混比。
6. **参考设备单一**：UB-REF-M4-v1 仅覆盖桌面 512MiB 档；移动端独立档位未定义，
   移动成绩暂不可与桌面同组。
7. **CPU FP32 单核吞吐**：核内 black_box 屏障使成绩为协议固定值而非峰值 FLOPS（已公开）。
8. **GPU/System 模块**：仍为 Unsupported 占位；GPU 加入须新 Overall 版本。

## 版本升级规则

任何算法语义、输入数据、权重、公式变化 → 新 algo_version / score_schema_id；
历史成绩保留原标记。参考基准冻结后只读。