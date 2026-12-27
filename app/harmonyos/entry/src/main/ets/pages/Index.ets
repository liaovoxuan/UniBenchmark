// UniBenchmark HarmonyOS ArkUI 主界面（7 屏 Tabs）
import { Engine } from '../engine/Engine';
import { common } from '@kit.AbilityKit';

@Entry
@Component
struct Index {
  @State tab: number = 0;
  @State deviceJson: string = '{}';
  @State resultJson: string = '';
  @State progress: number = 0;
  @State current: string = '';
  @State running: boolean = false;
  @State cpu: boolean = true;
  @State mem: boolean = true;
  @State sto: boolean = true;
  @State ai: boolean = true;
  private runId: number = 0;
  private timer: number = -1;

  aboutToAppear(): void {
    const ctx = getContext(this) as common.UIAbilityContext;
    Engine.init(ctx);
    this.deviceJson = Engine.device();
  }

  private poll(): void {
    this.timer = setInterval(() => {
      const p = JSON.parse(Engine.progress(this.runId)) as Record<string, Object>;
      this.progress = (p['progress'] as number) ?? this.progress;
      this.current = `${p['module'] ?? ''} / ${p['test'] ?? ''}`;
      const status = (p['status'] as string) ?? 'running';
      if (status !== 'running') {
        clearInterval(this.timer);
        this.running = false;
        this.resultJson = Engine.result(this.runId);
        this.tab = 3;
      }
    }, 250);
  }

  @Builder tabBar(t: string, i: number) {
    Column() { Text(t).fontSize(11).fontColor(this.tab === i ? '#0A84FF' : '#888') }
      .width('100%').padding(6)
  }

  build() {
    Tabs({ barPosition: BarPosition.End }) {
      TabContent() { this.Home() }.tabBar(this.tabBar('首页', 0))
      TabContent() { this.Device() }.tabBar(this.tabBar('设备', 1))
      TabContent() { this.Run() }.tabBar(this.tabBar('跑分', 2))
      TabContent() { this.Results() }.tabBar(this.tabBar('结果', 3))
      TabContent() { this.History() }.tabBar(this.tabBar('历史', 4))
      TabContent() { this.Ai() }.tabBar(this.tabBar('AI', 5))
      TabContent() { this.Settings() }.tabBar(this.tabBar('设置', 6))
    }.barMode(BarMode.Fixed)
  }

  @Builder Home() {
    Column({ space: 12 }) {
      Text('UniBenchmark').fontSize(28).fontWeight(FontWeight.Bold)
      Text('统一基准协议 UBP-1.0 · 评分 UBS-1.0 · 参考设备 Apple M4')
      Text('ArkTS + ArkUI 原生 · Rust 核心 · NAPI · 真实计算').fontSize(13).fontColor('#666')
      Button('开始跑分').onClick(() => { this.tab = 2; })
      Text(`Core ${Engine.coreVersion()} · ABI ${Engine.abiVersion()}`).fontSize(12)
    }.padding(20).alignItems(HorizontalAlign.Start).width('100%')
  }

  @Builder Device() {
    Column() {
      Text('设备信息').fontSize(22).fontWeight(FontWeight.Bold)
      Scroll() { Text(this.deviceJson).fontSize(12).padding(10) }.layoutWeight(1)
    }.padding(16).alignItems(HorizontalAlign.Start).width('100%')
  }

  @Builder Run() {
    Column({ space: 10 }) {
      Text('跑分').fontSize(22).fontWeight(FontWeight.Bold)
      Row({ space: 8 }) {
        Toggle({ type: ToggleType.Checkbox, isOn: this.cpu }).onChange((v) => this.cpu = v)
        Text('CPU')
        Toggle({ type: ToggleType.Checkbox, isOn: this.mem }).onChange((v) => this.mem = v)
        Text('内存')
        Toggle({ type: ToggleType.Checkbox, isOn: this.sto }).onChange((v) => this.sto = v)
        Text('存储')
        Toggle({ type: ToggleType.Checkbox, isOn: this.ai }).onChange((v) => this.ai = v)
        Text('AI')
      }
      Row({ space: 8 }) {
        Button('开始测试').enabled(!this.running).onClick(() => {
          const req = Engine.buildRequest(this.cpu, this.mem, this.sto, this.ai, 'cpu', 4, 30);
          const id = Engine.start(req);
          if (id > 0) { this.runId = id; this.running = true; this.poll(); }
        })
        Button('取消').enabled(this.running).onClick(() => Engine.cancel(this.runId))
      }
      Progress({ value: this.progress * 100, total: 100 }).width('100%')
      Text(`${this.current}  ${(this.progress * 100).toFixed(0)}%`).fontSize(12)
    }.padding(16).alignItems(HorizontalAlign.Start).width('100%')
  }

  @Builder Results() {
    Column() {
      Text('测试结果').fontSize(22).fontWeight(FontWeight.Bold)
      Scroll() { Text(this.resultJson || '暂无结果').fontSize(12).padding(10) }.layoutWeight(1)
    }.padding(16).alignItems(HorizontalAlign.Start).width('100%')
  }

  @Builder History() {
    Column() {
      Text('历史记录').fontSize(22).fontWeight(FontWeight.Bold)
      Scroll() { Text(Engine.history()).fontSize(12).padding(10) }.layoutWeight(1)
    }.padding(16).alignItems(HorizontalAlign.Start).width('100%')
  }

  @Builder Ai() {
    Column() {
      Text('AI Benchmark 详情').fontSize(22).fontWeight(FontWeight.Bold)
      Text('Micro-Model 测试档（28M），不代表大模型能力').fontSize(12).fontColor('#E67E22')
      Scroll() { Text(this.resultJson || '暂无 AI 结果').fontSize(12).padding(10) }.layoutWeight(1)
    }.padding(16).alignItems(HorizontalAlign.Start).width('100%')
  }

  @Builder Settings() {
    Column({ space: 8 }) {
      Text('设置').fontSize(22).fontWeight(FontWeight.Bold)
      Text(`模型: ${Engine.modelPath}`).fontSize(12)
      Text('协议: UBP-1.0 / UBS-1.0（固定）')
      Text('排行榜预留：统一 JSON 报告，未来接入需用户主动授权。').fontSize(12)
      Text('沙盒：模型与历史均在应用 filesDir；无额外权限申请。').fontSize(12)
    }.padding(16).alignItems(HorizontalAlign.Start).width('100%')
  }
}