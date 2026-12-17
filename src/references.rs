use crate::env_file::EnvDocument;
use crate::scanner::ProjectGroup;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceCandidate {
    pub var_name: String,
    pub source_label: String,
    pub resolved_value: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReferenceStore {
    #[serde(skip)]
    path: PathBuf,
    map: HashMap<PathBuf, HashMap<String, String>>,
}

impl ReferenceStore {
    pub fn load(base_dir: &Path) -> io::Result<Self> {
        let path = base_dir.join("references.json");
        if !path.exists() {
            return Ok(Self {
                path,
                map: HashMap::new(),
            });
        }
        let raw = fs::read_to_string(&path)?;
        let map: HashMap<PathBuf, HashMap<String, String>> =
            serde_json::from_str(&raw).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        Ok(Self { path, map })
    }

    pub fn save(&self) -> io::Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&self.map)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        fs::write(&self.path, json)
    }

    pub fn get(&self, file: &Path, key: &str) -> Option<&str> {
        self.map.get(file)?.get(key).map(String::as_str)
    }

    pub fn set(&mut self, file: &Path, key: String, expr: String) {
        self.map.entry(file.to_path_buf()).or_default().insert(key, expr);
    }

    pub fn remove(&mut self, file: &Path, key: &str) {
        if let Some(inner) = self.map.get_mut(file) {
            inner.remove(key);
            if inner.is_empty() {
                self.map.remove(file);
            }
        }
    }

    pub fn rename_file(&mut self, old_path: &Path, new_path: &Path) {
        if let Some(inner) = self.map.remove(old_path) {
            self.map.insert(new_path.to_path_buf(), inner);
        }
    }

    pub fn remove_file(&mut self, file: &Path) {
        self.map.remove(file);
    }

    pub fn entries(&self) -> &HashMap<PathBuf, HashMap<String, String>> {
        &self.map
    }
}

pub fn parse_ref_name(expr: &str) -> Option<&str> {
    let trimmed = expr.trim();
    let inner = if let Some(rest) = trimmed.strip_prefix("${") {
        rest.strip_suffix('}')?
    } else if let Some(rest) = trimmed.strip_prefix('$') {
        rest
    } else {
        return None;
    };
    if inner.is_empty()
        || !inner
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }
    Some(inner)
}

fn resolve_inner(
    expr: &str,
    current_file: &Path,
    current_key: Option<&str>,
    all_docs: &HashMap<PathBuf, EnvDocument>,
    refs: &ReferenceStore,
    visited: &mut HashSet<(PathBuf, String)>,
) -> Result<Option<String>, String> {
    let Some(target_key) = parse_ref_name(expr) else {
        return Ok(None);
    };

    // Check current file first (unless referencing the exact same key in the same file),
    // then other scanned files.
    let same_key_in_current = current_key == Some(target_key);
    let found = if !same_key_in_current {
        all_docs.get(current_file).and_then(|doc| {
            doc.pairs()
                .into_iter()
                .find(|(_, _, k, _)| *k == target_key)
                .map(|(_, _, _, v)| (current_file.to_path_buf(), v.to_string()))
        })
    } else {
        None
    }
    .or_else(|| {
        let mut paths: Vec<&PathBuf> = all_docs.keys().collect();
        paths.sort();
        for p in paths {
            if p == current_file {
                continue;
            }
            if let Some(doc) = all_docs.get(p) {
                if let Some((_, _, _, v)) = doc.pairs().into_iter().find(|(_, _, k, _)| *k == target_key) {
                    return Some((p.clone(), v.to_string()));
                }
            }
        }
        None
    });

    let Some((target_file, raw_val)) = found else {
        return Ok(None);
    };

    let visit_key = (target_file.clone(), target_key.to_string());
    if !visited.insert(visit_key.clone()) {
        return Err(format!("Circular reference detected for ${target_key}"));
    }

    let result = if let Some(nested_expr) = refs.get(&target_file, target_key) {
        match resolve_inner(
            nested_expr,
            &target_file,
            Some(target_key),
            all_docs,
            refs,
            visited,
        )? {
            Some(v) => Ok(Some(v)),
            None => Ok(Some(raw_val)),
        }
    } else {
        Ok(Some(raw_val))
    };

    visited.remove(&visit_key);
    result
}

#[cfg(test)]
pub fn resolve_value(
    expr: &str,
    current_file: &Path,
    all_docs: &HashMap<PathBuf, EnvDocument>,
    refs: &ReferenceStore,
) -> Result<Option<String>, String> {
    resolve_value_for_key(expr, current_file, None, all_docs, refs)
}

pub fn resolve_value_for_key(
    expr: &str,
    current_file: &Path,
    current_key: Option<&str>,
    all_docs: &HashMap<PathBuf, EnvDocument>,
    refs: &ReferenceStore,
) -> Result<Option<String>, String> {
    let mut visited = HashSet::new();
    resolve_inner(expr, current_file, current_key, all_docs, refs, &mut visited)
}

pub fn collect_candidates(
    query: &str,
    projects: &[ProjectGroup],
    docs: &HashMap<PathBuf, EnvDocument>,
) -> Vec<ReferenceCandidate> {
    let q = query.trim_start_matches('$').to_lowercase();
    let mut out = Vec::new();
    for proj in projects {
        for file in &proj.files {
            if let Some(doc) = docs.get(&file.path) {
                for (_, _, k, v) in doc.pairs() {
                    if q.is_empty() || k.to_lowercase().contains(&q) {
                        out.push(ReferenceCandidate {
                            var_name: k.to_string(),
                            source_label: format!("{} / {}", proj.name, file.filename),
                            resolved_value: v.to_string(),
                        });
                    }
                }
            }
        }
    }
    out
}

pub fn propagate_references(
    refs: &ReferenceStore,
    docs: &mut HashMap<PathBuf, EnvDocument>,
) -> Vec<PathBuf> {
    let snapshot = docs.clone();
    let mut changed = Vec::new();
    for (file_path, key_map) in refs.entries() {
        let mut file_dirty = false;
        for (key, expr) in key_map {
            if let Ok(Some(resolved)) =
                resolve_value_for_key(expr, file_path, Some(key.as_str()), &snapshot, refs)
            {
                if let Some(doc) = docs.get_mut(file_path) {
                    let current = doc
                        .pairs()
                        .into_iter()
                        .find(|(_, _, k, _)| *k == key.as_str())
                        .map(|(_, _, _, v)| v.to_string());
                    if current.as_deref() != Some(resolved.as_str()) && doc.set_pair_value(key, resolved) {
                        file_dirty = true;
                    }
                }
            }
        }
        if file_dirty {
            changed.push(file_path.clone());
        }
    }
    changed.sort();
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn resolves_references_falls_back_on_literals_and_guards_cycles() {
        let dir = tempdir().unwrap();
        let file_a = dir.path().join("a/.env");
        let file_b = dir.path().join("b/.env");

        let mut docs = HashMap::new();
        docs.insert(
            file_a.clone(),
            EnvDocument::parse(file_a.clone(), "COMMON_DB_SECRET=super_secret_123\n"),
        );
        docs.insert(
            file_b.clone(),
            EnvDocument::parse(file_b.clone(), "DB_SECRET=old\nBCRYPT=$2y$10$abc\n"),
        );

        let mut refs = ReferenceStore::load(dir.path()).unwrap();
        refs.set(&file_b, "DB_SECRET".into(), "$COMMON_DB_SECRET".into());

        // Resolves $COMMON_DB_SECRET across workspace
        let resolved = resolve_value("$COMMON_DB_SECRET", &file_b, &docs, &refs).unwrap();
        assert_eq!(resolved, Some("super_secret_123".to_string()));

        // Unknown / bcrypt falls back to literal (None)
        let lit = resolve_value("$2y$10$abc", &file_b, &docs, &refs).unwrap();
        assert_eq!(lit, None);

        // Propagates into file_b
        let changed = propagate_references(&refs, &mut docs);
        assert_eq!(changed, vec![file_b.clone()]);
        assert!(docs[&file_b].serialize().contains("DB_SECRET=super_secret_123"));

        // Cycle detection
        refs.set(&file_a, "X".into(), "$Y".into());
        refs.set(&file_a, "Y".into(), "$X".into());
        docs.get_mut(&file_a).unwrap().upsert_pair("X".into(), "".into());
        docs.get_mut(&file_a).unwrap().upsert_pair("Y".into(), "".into());
        assert!(resolve_value("$X", &file_a, &docs, &refs).is_err());

        // Same-name cross-file reference: file_b has NAME=$NAME, file_a has NAME=alice
        docs.get_mut(&file_a).unwrap().upsert_pair("NAME".into(), "alice".into());
        docs.get_mut(&file_b).unwrap().upsert_pair("NAME".into(), "$NAME".into());
        refs.set(&file_b, "NAME".into(), "$NAME".into());
        let same_name = resolve_value_for_key("$NAME", &file_b, Some("NAME"), &docs, &refs).unwrap();
        assert_eq!(same_name, Some("alice".to_string()));
    }
}
