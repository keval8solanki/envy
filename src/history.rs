use crate::env_file::EnvLine;
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct UndoStack {
    states: Vec<Vec<EnvLine>>,
    cursor: usize,
}

impl UndoStack {
    pub fn new(initial: Vec<EnvLine>) -> Self {
        Self {
            states: vec![initial],
            cursor: 0,
        }
    }

    pub fn push(&mut self, state: Vec<EnvLine>) {
        if self.states.get(self.cursor) == Some(&state) {
            return;
        }
        self.states.truncate(self.cursor + 1);
        self.states.push(state);
        self.cursor = self.states.len() - 1;
    }

    pub fn undo(&mut self) -> Option<Vec<EnvLine>> {
        if self.cursor == 0 {
            return None;
        }
        self.cursor -= 1;
        self.states.get(self.cursor).cloned()
    }

    pub fn redo(&mut self) -> Option<Vec<EnvLine>> {
        if self.cursor + 1 >= self.states.len() {
            return None;
        }
        self.cursor += 1;
        self.states.get(self.cursor).cloned()
    }

    pub fn can_undo(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_redo(&self) -> bool {
        self.cursor + 1 < self.states.len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffOp {
    Add,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub op: DiffOp,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionDiff {
    pub added: usize,
    pub removed: usize,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VersionEntry {
    pub id: String,
    pub timestamp: DateTime<Local>,
    pub content: String,
}

pub fn compute_diff(old_content: &str, new_content: &str) -> VersionDiff {
    let old_lines: Vec<&str> = old_content.lines().filter(|l| !l.trim().is_empty()).collect();
    let new_lines: Vec<&str> = new_content.lines().filter(|l| !l.trim().is_empty()).collect();
    let n = old_lines.len();
    let m = new_lines.len();

    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            if old_lines[i] == new_lines[j] {
                dp[i][j] = dp[i + 1][j + 1] + 1;
            } else {
                dp[i][j] = dp[i + 1][j].max(dp[i][j + 1]);
            }
        }
    }

    let mut lines = Vec::new();
    let mut added = 0usize;
    let mut removed = 0usize;
    let (mut i, mut j) = (0usize, 0usize);

    while i < n && j < m {
        if old_lines[i] == new_lines[j] {
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            removed += 1;
            lines.push(DiffLine {
                op: DiffOp::Remove,
                text: old_lines[i].to_string(),
            });
            i += 1;
        } else {
            added += 1;
            lines.push(DiffLine {
                op: DiffOp::Add,
                text: new_lines[j].to_string(),
            });
            j += 1;
        }
    }
    while i < n {
        removed += 1;
        lines.push(DiffLine {
            op: DiffOp::Remove,
            text: old_lines[i].to_string(),
        });
        i += 1;
    }
    while j < m {
        added += 1;
        lines.push(DiffLine {
            op: DiffOp::Add,
            text: new_lines[j].to_string(),
        });
        j += 1;
    }

    VersionDiff {
        added,
        removed,
        lines,
    }
}

pub struct HistoryStore {
    dir: PathBuf,
}

impl HistoryStore {
    pub fn new(base_dir: &Path) -> Self {
        Self {
            dir: base_dir.join("history"),
        }
    }

    fn file_path_for(&self, env_path: &Path) -> PathBuf {
        let mut hasher = Sha256::new();
        hasher.update(env_path.to_string_lossy().as_bytes());
        let hash = hex::encode(hasher.finalize());
        self.dir.join(format!("{hash}.json"))
    }

    pub fn load(&self, env_path: &Path) -> io::Result<Vec<VersionEntry>> {
        let path = self.file_path_for(env_path);
        if !path.exists() {
            return Ok(Vec::new());
        }
        let raw = fs::read_to_string(path)?;
        serde_json::from_str(&raw).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    pub fn append(&self, env_path: &Path, content: &str) -> io::Result<Vec<VersionEntry>> {
        let mut entries = self.load(env_path)?;
        if entries.first().map(|e| e.content.as_str()) == Some(content) {
            return Ok(entries);
        }
        let now = Local::now();
        let entry = VersionEntry {
            id: format!("{}", now.timestamp_nanos_opt().unwrap_or_default()),
            timestamp: now,
            content: content.to_string(),
        };
        entries.insert(0, entry);
        entries.truncate(50);

        fs::create_dir_all(&self.dir)?;
        let json = serde_json::to_string_pretty(&entries)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        fs::write(self.file_path_for(env_path), json)?;
        Ok(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env_file::QuoteStyle;
    use tempfile::tempdir;

    fn pair(id: u64, k: &str, v: &str) -> EnvLine {
        EnvLine::Pair {
            id,
            key: k.into(),
            value: v.into(),
            quote: QuoteStyle::None,
            exported: false,
        }
    }

    #[test]
    fn undo_redo_truncates_tail_on_new_edit() {
        let s0 = vec![pair(1, "A", "1")];
        let s1 = vec![pair(1, "A", "2")];
        let s2 = vec![pair(1, "A", "3")];
        let s3 = vec![pair(1, "A", "4")];

        let mut stack = UndoStack::new(s0.clone());
        stack.push(s1.clone());
        stack.push(s2.clone());

        assert_eq!(stack.undo(), Some(s1.clone()));
        assert_eq!(stack.undo(), Some(s0.clone()));
        assert_eq!(stack.undo(), None);
        assert_eq!(stack.redo(), Some(s1.clone()));

        stack.push(s3.clone());
        assert!(!stack.can_redo());
        assert_eq!(stack.undo(), Some(s1));
    }

    #[test]
    fn computes_git_style_diff_and_persists_history() {
        let diff = compute_diff("PORT=3000\nFOO=bar\n", "PORT=8080\nFOO=bar\nNEW=1\n");
        assert_eq!(diff.added, 2);
        assert_eq!(diff.removed, 1);
        assert!(diff.lines.contains(&DiffLine {
            op: DiffOp::Remove,
            text: "PORT=3000".into()
        }));
        assert!(diff.lines.contains(&DiffLine {
            op: DiffOp::Add,
            text: "PORT=8080".into()
        }));
        assert!(diff.lines.contains(&DiffLine {
            op: DiffOp::Add,
            text: "NEW=1".into()
        }));

        let dir = tempdir().unwrap();
        let store = HistoryStore::new(dir.path());
        let target = PathBuf::from("/tmp/proj/.env");

        let v1 = store.append(&target, "PORT=3000\n").unwrap();
        assert_eq!(v1.len(), 1);
        // Duplicate consecutive content should not create a redundant entry
        let v1_dup = store.append(&target, "PORT=3000\n").unwrap();
        assert_eq!(v1_dup.len(), 1);

        let v2 = store.append(&target, "PORT=8080\n").unwrap();
        assert_eq!(v2.len(), 2);
        assert_eq!(store.load(&target).unwrap().len(), 2);
    }
}
