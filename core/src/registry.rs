//! Benchmark Registry：内置模块注册。v0.1 不开放第三方动态加载（见 plugin.rs）。
use serde_json::Value;

use crate::error::{Result, UbError};
use crate::results::{ModuleResult, RunCtx};

pub trait BenchmarkModule: Send + Sync {
    fn id(&self) -> &'static str;
    fn available(&self) -> bool { true }
    /// 按计划顺序返回测试 id 列表（用于整体进度折算）
    fn plan(&self, cfg: &Value) -> Result<Vec<String>>;
    fn run(&self, ctx: &mut RunCtx, cfg: &Value) -> Result<ModuleResult>;
}

pub struct Registry {
    modules: Vec<Box<dyn BenchmarkModule>>,
}

impl Registry {
    pub fn builtin() -> Self {
        let mut r = Self { modules: vec![] };
        r.register(Box::new(crate::modules::cpu::CpuModule));
        r.register(Box::new(crate::modules::memory::MemoryModule));
        r.register(Box::new(crate::modules::storage::StorageModule));
        #[cfg(feature = "ai")]
        r.register(Box::new(crate::modules::ai::AiModule));
        #[cfg(not(feature = "ai"))]
        r.register(Box::new(crate::modules::PlannedModule {
            name: "ai", reason: "core built without 'ai' feature (llama.cpp bridge not linked)",
        }));
        r.register(Box::new(crate::modules::PlannedModule {
            name: "gpu", reason: "GPU module planned for v0.2 (Metal backend)",
        }));
        r.register(Box::new(crate::modules::PlannedModule {
            name: "system", reason: "System module planned for v0.2",
        }));
        r
    }

    /// UBP-1.0 (algo v2) 模块集
    pub fn builtin_v2() -> Self {
        let mut r = Self { modules: vec![] };
        r.register(Box::new(crate::modules::v2::cpu::CpuV2));
        r.register(Box::new(crate::modules::v2::memory::MemoryV2));
        r.register(Box::new(crate::modules::v2::storage::StorageV2));
        #[cfg(feature = "ai")]
        r.register(Box::new(crate::modules::v2::ai::AiV2));
        #[cfg(not(feature = "ai"))]
        r.register(Box::new(crate::modules::PlannedModule {
            name: "ai", reason: "core built without 'ai' feature (llama.cpp bridge not linked)",
        }));
        r.register(Box::new(crate::modules::PlannedModule {
            name: "gpu", reason: "GPU module planned (not in UBP-1.0 overall v1)",
        }));
        r.register(Box::new(crate::modules::PlannedModule {
            name: "system", reason: "System module planned",
        }));
        r
    }

    pub fn register(&mut self, m: Box<dyn BenchmarkModule>) {
        self.modules.push(m);
    }

    pub fn get(&self, id: &str) -> Result<&dyn BenchmarkModule> {
        self.modules.iter().map(|b| b.as_ref()).find(|m| m.id() == id)
            .ok_or_else(|| UbError::InvalidArg(format!("unknown module: {id}")))
    }

    pub fn ids(&self) -> Vec<&'static str> {
        self.modules.iter().map(|m| m.id()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_modules_registered() {
        let r = Registry::builtin();
        for id in ["cpu", "memory", "storage", "ai", "gpu", "system"] {
            assert!(r.get(id).is_ok(), "module {id} must be registered");
        }
        assert!(r.get("cpu").unwrap().available());
        assert!(!r.get("gpu").unwrap().available());
        assert!(r.get("nonexistent").is_err());
    }

    #[test]
    fn cpu_plan_has_six_tests() {
        let r = Registry::builtin();
        let plan = r.get("cpu").unwrap().plan(&serde_json::json!({})).unwrap();
        assert_eq!(plan.len(), 6);
    }
}