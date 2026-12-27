//! SQLite 历史记录。单文件库，离线可用。
use rusqlite::{params, Connection};
use serde_json::{json, Value};

use crate::error::Result;
use crate::results::RunResult;
use crate::{ALGO_VERSION, UB_VERSION};

pub fn open(path: Option<&str>) -> Result<Connection> {
    let conn = match path {
        Some(p) => Connection::open(p)?,
        None => Connection::open_in_memory()?,
    };
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         CREATE TABLE IF NOT EXISTS runs(
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            started_at TEXT NOT NULL,
            finished_at TEXT,
            status TEXT NOT NULL,
            ub_version TEXT NOT NULL,
            algo_version INTEGER NOT NULL,
            device_json TEXT NOT NULL,
            request_json TEXT NOT NULL,
            result_json TEXT
         );",
    )?;
    Ok(conn)
}

pub fn insert_run_start(conn: &Connection, started_at: &str, device: &Value, req: &Value) -> Result<u64> {
    insert_run_start_algo(conn, started_at, device, req, ALGO_VERSION)
}

pub fn insert_run_start_algo(conn: &Connection, started_at: &str, device: &Value, req: &Value, algo: u32) -> Result<u64> {
    conn.execute(
        "INSERT INTO runs(started_at,status,ub_version,algo_version,device_json,request_json)
         VALUES(?1,'running',?2,?3,?4,?5)",
        params![started_at, UB_VERSION, algo, device.to_string(), req.to_string()],
    )?;
    Ok(conn.last_insert_rowid() as u64)
}

pub fn finish_run(conn: &Connection, run_id: u64, result: &RunResult) -> Result<()> {
    conn.execute(
        "UPDATE runs SET finished_at=?1, status=?2, result_json=?3 WHERE id=?4",
        params![result.finished_at, result.status, serde_json::to_string(result)?, run_id as i64],
    )?;
    Ok(())
}

pub fn get_run(conn: &Connection, run_id: u64) -> Result<Option<RunResult>> {
    let mut stmt = conn.prepare("SELECT result_json FROM runs WHERE id=?1")?;
    let mut rows = stmt.query(params![run_id as i64])?;
    match rows.next()? {
        Some(row) => {
            let s: Option<String> = row.get(0)?;
            match s {
                Some(s) => Ok(Some(serde_json::from_str(&s)?)),
                None => Ok(None), // 仍在运行
            }
        }
        None => Ok(None),
    }
}

pub fn list_history(conn: &Connection, limit: i64) -> Result<Value> {
    let mut stmt = conn.prepare(
        "SELECT id, started_at, finished_at, status, ub_version, algo_version, result_json
         FROM runs ORDER BY id DESC LIMIT ?1",
    )?;
    let mut rows = stmt.query(params![limit.max(1).min(1000)])?;
    let mut items = Vec::new();
    while let Some(row) = rows.next()? {
        let result_json: Option<String> = row.get(6)?;
        let parsed = result_json.as_deref().and_then(|s| serde_json::from_str::<Value>(s).ok());
        let scores = parsed.as_ref().map(|v| {
            let ov = v["scores"]["overall_v1"].clone();
            if ov.is_null() { v["scores"]["total"].clone() } else { ov }
        }).unwrap_or(Value::Null);
        let protocol = parsed.as_ref().map(|v| v["protocol_id"].clone()).unwrap_or(json!("legacy-0.1"));
        let score_schema = parsed.as_ref().map(|v| v["score_schema_id"].clone()).unwrap_or(json!("legacy-0.1"));
        let module_scores = result_json.as_deref()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .map(|v| v["scores"]["modules"].clone())
            .unwrap_or(Value::Null);
        items.push(json!({
            "run_id": row.get::<_, i64>(0)?,
            "started_at": row.get::<_, String>(1)?,
            "finished_at": row.get::<_, Option<String>>(2)?,
            "status": row.get::<_, String>(3)?,
            "ub_version": row.get::<_, String>(4)?,
            "algo_version": row.get::<_, i64>(5)?,
            "total_score": scores,
            "protocol_id": protocol,
            "score_schema_id": score_schema,
            "module_scores": module_scores,
        }));
    }
    Ok(json!({"runs": items}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_memory_db() {
        let conn = open(None).unwrap();
        let id = insert_run_start(&conn, "2026-01-01T00:00:00Z", &json!({"cpu_model": "Test"}), &json!({"modules": ["cpu"]})).unwrap();
        assert_eq!(id, 1);
        assert!(get_run(&conn, id).unwrap().is_none()); // running

        let mut r = crate::results::RunResult {
            schema_version: 1, protocol_id: "legacy-0.1".into(), score_schema_id: "legacy-0.1".into(),
            reference_profile_id: None, ub_version: UB_VERSION.into(), algo_version: 1,
            run_id: id, status: "completed".into(),
            started_at: "2026-01-01T00:00:00Z".into(), finished_at: Some("2026-01-01T00:01:00Z".into()),
            device: json!({}), request: json!({}), modules: vec![],
            scores: json!({"total": 1234.0, "modules": {"cpu": 1234.0}}), warnings: vec![],
        };
        finish_run(&conn, id, &r).unwrap();
        r.status = "completed".into();
        let loaded = get_run(&conn, id).unwrap().unwrap();
        assert_eq!(loaded.run_id, id);
        assert_eq!(loaded.scores["total"].as_f64(), Some(1234.0));

        let hist = list_history(&conn, 10).unwrap();
        assert_eq!(hist["runs"].as_array().unwrap().len(), 1);
        assert_eq!(hist["runs"][0]["total_score"].as_f64(), Some(1234.0));
        assert!(get_run(&conn, 999).unwrap().is_none());
    }
}