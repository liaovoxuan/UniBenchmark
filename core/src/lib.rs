//! Universal Benchmark Core — 跨平台统一跑分引擎
//! C ABI 见 core/include/ub_core.h 与 docs/INTERFACE_SPEC.md

pub mod db;
pub mod error;
pub mod ffi;
pub mod hwinfo;
pub mod modules;
pub mod platform;
pub mod plugin;
pub mod registry;
pub mod report;
pub mod results;
pub mod scheduler;
pub mod scoring;
pub mod ubs1;

pub const UB_VERSION: &str = env!("CARGO_PKG_VERSION");
/// 算法版本：任何影响成绩可比性的算法变更必须递增
pub const ALGO_VERSION: u32 = 1;
pub const SCHEMA_VERSION: u32 = 1;
pub const ABI_VERSION: u32 = 1;