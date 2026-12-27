//! 插件机制 v0.1：仅定义插件契约与内置注册，不开放第三方动态加载。
//! 第三方插件必须声明：唯一 id、版本、测试模块、输入参数、输出结构、能力权限。
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Result, UbError};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    /// 反向域名唯一标识，如 com.example.mybench
    pub id: String,
    pub version: String,
    /// 声明的测试模块 id 列表
    pub modules: Vec<String>,
    /// 输入参数 JSON Schema
    pub input_schema: Value,
    /// 输出数据 JSON Schema
    pub output_schema: Value,
    /// 能力权限声明（白名单）：如 "storage:temp-dir", "cpu:compute"
    /// 插件运行时只能获得声明过的能力，不得直接获得任意系统权限。
    pub permissions: Vec<String>,
}

const ALLOWED_PERMISSIONS: &[&str] = &[
    "cpu:compute", "memory:allocate", "storage:temp-dir", "gpu:compute", "ai:inference",
];

impl PluginManifest {
    pub fn validate(&self) -> Result<()> {
        if self.id.is_empty() || !self.id.contains('.') {
            return Err(UbError::InvalidArg("plugin id must be reverse-domain".into()));
        }
        if semver_lite(&self.version).is_none() {
            return Err(UbError::InvalidArg("plugin version must be x.y.z".into()));
        }
        if self.modules.is_empty() {
            return Err(UbError::InvalidArg("plugin must declare at least one module".into()));
        }
        if !self.input_schema.is_object() || !self.output_schema.is_object() {
            return Err(UbError::InvalidArg("input/output schemas must be objects".into()));
        }
        for p in &self.permissions {
            if !ALLOWED_PERMISSIONS.contains(&p.as_str()) {
                return Err(UbError::InvalidArg(format!("unknown permission: {p}")));
            }
        }
        Ok(())
    }
}

fn semver_lite(v: &str) -> Option<(u32, u32, u32)> {
    let parts: Vec<&str> = v.split('.').collect();
    if parts.len() != 3 { return None; }
    Some((parts[0].parse().ok()?, parts[1].parse().ok()?, parts[2].parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn good() -> PluginManifest {
        PluginManifest {
            id: "com.example.bench".into(), version: "1.0.0".into(),
            modules: vec!["mytest".into()],
            input_schema: json!({"type": "object"}), output_schema: json!({"type": "object"}),
            permissions: vec!["cpu:compute".into()],
        }
    }

    #[test]
    fn valid_manifest() { assert!(good().validate().is_ok()); }

    #[test]
    fn rejects_bad_id_version_perms() {
        let mut m = good(); m.id = "nope".into();
        assert!(m.validate().is_err());
        let mut m = good(); m.version = "1.0".into();
        assert!(m.validate().is_err());
        let mut m = good(); m.permissions = vec!["system:root".into()];
        assert!(m.validate().is_err());
        let mut m = good(); m.modules = vec![];
        assert!(m.validate().is_err());
    }
}