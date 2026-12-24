use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

use chrono::Local;

/// Ring buffer de log (300 linhas) + espelho opcional em arquivo, igual à v1.
pub struct LogBus {
    lines: Mutex<VecDeque<String>>,
    max: usize,
    file: Option<PathBuf>,
}

impl LogBus {
    pub fn new(max: usize, file: Option<PathBuf>) -> Self {
        Self {
            lines: Mutex::new(VecDeque::with_capacity(max.min(1024))),
            max,
            file,
        }
    }

    pub fn push(&self, msg: impl AsRef<str>) {
        let clean = msg.as_ref().replace(['\r', '\n'], " ");
        let line: String = clean.chars().take(1000).collect();
        {
            let mut lines = self.lines.lock().unwrap_or_else(|e| e.into_inner());
            if lines.len() >= self.max {
                lines.pop_front();
            }
            lines.push_back(line.clone());
        }
        if let Some(path) = &self.file {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
                let stamp = Local::now().format("%Y-%m-%d %H:%M:%S");
                let _ = writeln!(file, "{stamp} {line}");
            }
        }
    }

    pub fn lines(&self) -> Vec<String> {
        self.lines
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect()
    }
}
