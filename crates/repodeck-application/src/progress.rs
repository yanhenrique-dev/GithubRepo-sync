use std::sync::Mutex;

use repodeck_domain::models::ProgressResponse;
use tokio::sync::broadcast;

#[derive(Debug, Clone)]
struct ProgressEntry {
    name: String,
    phase: String,
    downloaded: u64,
    total: Option<u64>,
    updated_at: f64,
    seq: u64,
}

#[derive(Debug)]
pub struct ProgressBus {
    entries: Mutex<Vec<ProgressEntry>>,
    seq: Mutex<u64>,
    tx: broadcast::Sender<ProgressResponse>,
}

impl Default for ProgressBus {
    fn default() -> Self {
        Self::new()
    }
}

impl ProgressBus {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(128);
        Self {
            entries: Mutex::new(Vec::new()),
            seq: Mutex::new(0),
            tx,
        }
    }

    fn now() -> f64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0)
    }

    fn next_seq(&self) -> u64 {
        let mut seq = self.seq.lock().unwrap_or_else(|e| e.into_inner());
        *seq += 1;
        *seq
    }

    fn entry_snapshot(entry: &ProgressEntry, active: bool) -> ProgressResponse {
        let percent = entry.total.filter(|t| *t > 0).map(|total| {
            ((entry.downloaded as f64) * 100.0 / (total as f64) * 10.0).round() / 10.0
        });
        ProgressResponse {
            active,
            name: Some(entry.name.clone()),
            phase: Some(entry.phase.clone()),
            downloaded: entry.downloaded,
            total: entry.total,
            percent: percent.map(|p| p.min(100.0)),
        }
    }

    fn snapshot_current(&self) -> ProgressResponse {
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let mut active: Vec<&ProgressEntry> = entries
            .iter()
            .filter(|entry| entry.phase == "downloading")
            .collect();
        active.sort_by_key(|entry| entry.seq);
        let Some(entry) = active.last() else {
            return ProgressResponse {
                active: false,
                downloaded: 0,
                ..ProgressResponse::default()
            };
        };
        Self::entry_snapshot(entry, true)
    }

    fn emit(&self) {
        let snapshot = self.snapshot_current();
        let _ = self.tx.send(snapshot);
    }

    fn emit_entry(&self, name: &str, active: bool) {
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = entries.iter().rev().find(|entry| entry.name == name) {
            let _ = self.tx.send(Self::entry_snapshot(entry, active));
        }
    }

    pub fn start(&self, name: &str, total: Option<u64>) {
        let seq = self.next_seq();
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = entries.iter_mut().find(|entry| entry.name == name) {
            entry.phase = "downloading".to_string();
            entry.downloaded = 0;
            entry.total = total.filter(|t| *t > 0);
            entry.updated_at = Self::now();
            entry.seq = seq;
        } else {
            entries.push(ProgressEntry {
                name: name.to_string(),
                phase: "downloading".to_string(),
                downloaded: 0,
                total: total.filter(|t| *t > 0),
                updated_at: Self::now(),
                seq,
            });
        }
        drop(entries);
        self.emit();
    }

    pub fn update(&self, name: &str, downloaded: u64, total: Option<u64>) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entry) = entries.iter_mut().find(|entry| entry.name == name) else {
            return;
        };
        entry.downloaded = downloaded;
        if let Some(total) = total.filter(|t| *t > 0) {
            entry.total = Some(total);
        }
        entry.updated_at = Self::now();
        drop(entries);
        self.emit();
    }

    pub fn finish(&self, name: &str) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = entries.iter_mut().find(|entry| entry.name == name) {
            entry.phase = "done".to_string();
            entry.updated_at = Self::now();
        }
        drop(entries);
        self.emit_entry(name, false);
    }

    pub fn fail(&self, name: &str) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = entries.iter_mut().find(|entry| entry.name == name) {
            entry.phase = "error".to_string();
            entry.updated_at = Self::now();
        }
        drop(entries);
        self.emit_entry(name, false);
    }

    pub fn clear(&self, name: &str) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries.retain(|entry| entry.name != name);
        drop(entries);
        self.emit();
    }

    pub fn reset(&self) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries.clear();
        drop(entries);
        self.emit();
    }

    pub fn current(&self) -> ProgressResponse {
        self.snapshot_current()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ProgressResponse> {
        self.tx.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_lifecycle_and_percent() {
        let bus = ProgressBus::new();
        assert!(!bus.current().active);
        bus.start("repo", Some(100));
        bus.update("repo", 25, None);
        let cur = bus.current();
        assert!(cur.active);
        assert_eq!(cur.name.as_deref(), Some("repo"));
        assert_eq!(cur.percent, Some(25.0));
        bus.finish("repo");
        assert!(!bus.current().active);
        bus.start("n", None);
        bus.update("n", 10, None);
        assert_eq!(bus.current().percent, None);
    }

    #[test]
    fn broadcast_inclui_nome_e_fase_no_fim() {
        let bus = ProgressBus::new();
        let mut rx = bus.subscribe();
        bus.start("repo", Some(100));
        let started = rx.try_recv().expect("evento start");
        assert!(started.active);
        assert_eq!(started.name.as_deref(), Some("repo"));
        bus.update("repo", 50, None);
        let updated = rx.try_recv().expect("evento update");
        assert_eq!(updated.percent, Some(50.0));
        bus.finish("repo");
        let finished = rx.try_recv().expect("evento finish");
        assert!(!finished.active);
        assert_eq!(finished.name.as_deref(), Some("repo"));
        assert_eq!(finished.phase.as_deref(), Some("done"));
    }
}
