// UniBenchmark HarmonyOS ArkTS 引擎封装（NAPI → Rust C ABI v1）
import ub from 'libub_napi.so';
import { common } from '@kit.AbilityKit';
import { fileIo } from '@kit.CoreFileKit';

export class Engine {
  private static handle: number = 0;
  static modelPath: string = '';
  static readonly MODEL_SHA = 'f84112155ccfadb50e9a2cd06efb4a91e4bca6e8f2062352fb186967864ca77c';

  static init(ctx: common.UIAbilityContext): void {
    if (Engine.handle !== 0) return;
    const dir = ctx.filesDir + '/unibenchmark';
    if (!fileIo.accessSync(dir)) fileIo.mkdirSync(dir);
    Engine.handle = ub.create(dir + '/history.db');
    // 模型从 rawfile 提取到沙盒
    const dst = dir + '/localai-pro-birthday-q4_k_m.gguf';
    if (!fileIo.accessSync(dst)) {
      const rm = ctx.resourceManager;
      const data = rm.getRawFileContentSync('localai-pro-birthday-q4_k_m.gguf');
      const f = fileIo.openSync(dst, fileIo.OpenMode.CREATE | fileIo.OpenMode.WRITE_ONLY);
      fileIo.writeSync(f.fd, data.buffer);
      fileIo.closeSync(f);
    }
    Engine.modelPath = dst;
  }

  static device(): string { return ub.device(Engine.handle) ?? '{}'; }
  static history(): string { return ub.history(Engine.handle, 50) ?? '{"runs":[]}'; }
  static abiVersion(): number { return ub.abiVersion(); }
  static coreVersion(): string { return ub.coreVersion(); }

  static buildRequest(cpu: boolean, mem: boolean, sto: boolean, ai: boolean,
                      backend: string, threads: number, sustained: number): string {
    const modules: string[] = [];
    if (cpu) modules.push('cpu');
    if (mem) modules.push('memory');
    if (sto) modules.push('storage');
    if (ai) modules.push('ai');
    const req: Record<string, Object> = { 'modules': modules, 'protocol': 'UBP-1.0' };
    if (ai && Engine.modelPath) {
      req['ai'] = {
        'model_path': Engine.modelPath, 'expected_sha256': Engine.MODEL_SHA,
        'backend': backend, 'threads': threads, 'sustained_secs': sustained
      } as Record<string, Object>;
    }
    return JSON.stringify(req);
  }

  static start(req: string): number { return ub.start(Engine.handle, req); }
  static cancel(id: number): number { return ub.cancel(Engine.handle, id); }
  static progress(id: number): string { return ub.progress(Engine.handle, id) ?? '{}'; }
  static result(id: number): string { return ub.result(Engine.handle, id) ?? '{}'; }
}