//! The full text trace of a scene: one JSON line per event, appended as it happens to
//! `<sessions dir>/<id>.trace.jsonl`, so nothing is lost if the server stops mid-scene. It holds
//! what the partner was told (system prompt, each turn's note), every reply the model wrote
//! (including ones that failed a check), what the voice engine did, and scene events. No audio:
//! recordings are not kept (the user's choice, 2026-10-19).

use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::{Map, Value};

#[derive(Clone)]
pub struct Trace {
    file: Option<Arc<Mutex<std::fs::File>>>,
    t0: Instant,
}

impl Trace {
    /// Appends to `path`; if it cannot be opened the trace is off and the scene carries on.
    pub fn open(path: &Path, t0: Instant) -> Self {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| tracing::warn!("no trace for this scene ({}): {e}", path.display()))
            .ok()
            .map(|f| Arc::new(Mutex::new(f)));
        Self { file, t0 }
    }

    /// A trace that records nothing (tests).
    #[cfg(test)]
    pub fn off() -> Self {
        Self {
            file: None,
            t0: Instant::now(),
        }
    }

    /// One event: `data` is a JSON object (anything else is stored under "data").
    pub fn event(&self, kind: &str, data: Value) {
        let Some(file) = &self.file else { return };
        let mut obj = match data {
            Value::Object(m) => m,
            other => {
                let mut m = Map::new();
                m.insert("data".into(), other);
                m
            }
        };
        obj.insert("type".into(), kind.into());
        obj.insert(
            "at_ms".into(),
            (self.t0.elapsed().as_millis() as u64).into(),
        );
        let line = Value::Object(obj).to_string();
        if let Ok(mut f) = file.lock() {
            let _ = writeln!(f, "{line}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn events_are_appended_one_json_line_each() {
        let path = std::env::temp_dir().join(format!("improv-trace-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let t = Trace::open(&path, Instant::now());
        t.event("player", json!({"text": "I know!"}));
        t.event("note", json!("plain value"));
        let again = t.clone(); // clones share the file
        again.event("end", json!({}));
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0]["type"], "player");
        assert_eq!(lines[0]["text"], "I know!");
        assert_eq!(lines[1]["data"], "plain value");
        assert!(lines[2]["at_ms"].is_u64());
        std::fs::remove_file(path).unwrap();
        Trace::off().event("ignored", json!({}));
    }
}
