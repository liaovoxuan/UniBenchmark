pub mod cpu;
pub mod memory;
pub mod storage;
pub mod v2;

#[cfg(feature = "ai")]
pub mod ai;

/// 未实现模块占位（GPU / System）：注册但标记不可用，请求时返回 UB_ERR_UNSUPPORTED。
/// 绝不返回伪造成绩。
pub struct PlannedModule {
    pub name: &'static str,
    pub reason: &'static str,
}

impl crate::registry::BenchmarkModule for PlannedModule {
    fn id(&self) -> &'static str { self.name }
    fn available(&self) -> bool { false }
    fn plan(&self, _cfg: &serde_json::Value) -> crate::error::Result<Vec<String>> {
        Err(crate::error::UbError::Unsupported(format!("{}: {}", self.name, self.reason)))
    }
    fn run(&self, _ctx: &mut crate::results::RunCtx, _cfg: &serde_json::Value)
        -> crate::error::Result<crate::results::ModuleResult> {
        Err(crate::error::UbError::Unsupported(format!("{}: {}", self.name, self.reason)))
    }
}