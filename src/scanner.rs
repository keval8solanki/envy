use chrono::{DateTime, Local};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use ignore::{DirEntry, Error as IgnoreError, ParallelVisitor, ParallelVisitorBuilder, WalkBuilder, WalkState};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvFileEntry {
    pub path: PathBuf,
    pub filename: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectGroup {
    pub name: String,
    pub root: PathBuf,
    pub files: Vec<EnvFileEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanResult {
    pub projects: Vec<ProjectGroup>,
    pub total_files: usize,
    pub skipped_errors: usize,
}

fn build_gitignore(root: &Path, ignore_patterns: &str) -> Gitignore {
    let mut builder = GitignoreBuilder::new(root);
    for line in ignore_patterns.lines() {
        let _ = builder.add_line(None, line);
    }
    builder.build().unwrap_or_else(|_| Gitignore::empty())
}

fn find_project_root_cached(
    file_path: &Path,
    scan_root: &Path,
    git_cache: &mut HashMap<PathBuf, Option<PathBuf>>,
) -> PathBuf {
    let parent = file_path.parent().unwrap_or(scan_root);
    let mut cur = parent;
    let mut visited = Vec::new();
    let resolved_git: Option<PathBuf>;

    loop {
        if let Some(cached) = git_cache.get(cur) {
            resolved_git = cached.clone();
            break;
        }
        visited.push(cur.to_path_buf());
        if cur.join(".git").exists() {
            resolved_git = Some(cur.to_path_buf());
            break;
        }
        if cur == scan_root {
            resolved_git = None;
            break;
        }
        match cur.parent() {
            Some(p) if p.starts_with(scan_root) || p == scan_root => cur = p,
            _ => {
                resolved_git = None;
                break;
            }
        }
    }

    for dir in visited {
        git_cache.insert(dir, resolved_git.clone());
    }

    resolved_git.unwrap_or_else(|| parent.to_path_buf())
}

#[derive(Default)]
struct ScanBatch {
    entries: Vec<EnvFileEntry>,
    skipped_errors: usize,
}

struct EnvVisitorBuilder {
    inc: Arc<Gitignore>,
    shared: Arc<Mutex<ScanBatch>>,
}

impl<'s> ParallelVisitorBuilder<'s> for EnvVisitorBuilder {
    fn build(&mut self) -> Box<dyn ParallelVisitor + 's> {
        Box::new(EnvVisitor {
            inc: Arc::clone(&self.inc),
            shared: Arc::clone(&self.shared),
            local_entries: Vec::new(),
            local_errors: 0,
        })
    }
}

struct EnvVisitor {
    inc: Arc<Gitignore>,
    shared: Arc<Mutex<ScanBatch>>,
    local_entries: Vec<EnvFileEntry>,
    local_errors: usize,
}

impl ParallelVisitor for EnvVisitor {
    fn visit(&mut self, entry: Result<DirEntry, IgnoreError>) -> WalkState {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => {
                self.local_errors += 1;
                return WalkState::Continue;
            }
        };
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            return WalkState::Continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".envyignore"
            || name == ".envyinclude"
            || !self.inc.matched(Path::new(&name), false).is_ignore()
        {
            return WalkState::Continue;
        }
        let path = entry.into_path();
        self.local_entries.push(EnvFileEntry {
            path,
            filename: name,
        });
        WalkState::Continue
    }
}

impl Drop for EnvVisitor {
    fn drop(&mut self) {
        if self.local_entries.is_empty() && self.local_errors == 0 {
            return;
        }
        if let Ok(mut guard) = self.shared.lock() {
            guard.entries.append(&mut self.local_entries);
            guard.skipped_errors += self.local_errors;
        }
    }
}

pub fn scan_workspace(
    roots: &[PathBuf],
    ignore_patterns: &str,
    include_patterns: &str,
) -> ScanResult {
    let mut grouped: BTreeMap<PathBuf, Vec<EnvFileEntry>> = BTreeMap::new();
    let mut total_files = 0usize;
    let mut skipped_errors = 0usize;

    for root in roots {
        if !root.exists() {
            continue;
        }
        let gi = build_gitignore(root, ignore_patterns);
        let inc = Arc::new(build_gitignore(root, include_patterns));
        let shared = Arc::new(Mutex::new(ScanBatch::default()));

        let walker = WalkBuilder::new(root)
            .hidden(false)
            .git_ignore(false)
            .git_global(false)
            .git_exclude(false)
            .ignore(false)
            .parents(false)
            .filter_entry(move |entry| {
                if entry.depth() == 0 {
                    return true;
                }
                let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                !gi.matched(entry.path(), is_dir).is_ignore()
            })
            .build_parallel();

        let mut builder = EnvVisitorBuilder {
            inc,
            shared: Arc::clone(&shared),
        };
        walker.visit(&mut builder);

        let batch = match shared.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(poisoned) => std::mem::take(&mut *poisoned.into_inner()),
        };

        skipped_errors += batch.skipped_errors;
        let mut git_cache: HashMap<PathBuf, Option<PathBuf>> = HashMap::new();
        for entry in batch.entries {
            let proj_root = find_project_root_cached(&entry.path, root, &mut git_cache);
            grouped.entry(proj_root).or_default().push(entry);
            total_files += 1;
        }
    }

    let mut projects: Vec<ProjectGroup> = grouped
        .into_iter()
        .map(|(proj_root, mut files)| {
            files.sort_by(|a, b| a.filename.cmp(&b.filename).then(a.path.cmp(&b.path)));
            let name = proj_root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| proj_root.display().to_string());
            ProjectGroup {
                name,
                root: proj_root,
                files,
            }
        })
        .collect();

    projects.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.root.cmp(&b.root)));

    ScanResult {
        projects,
        total_files,
        skipped_errors,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanCache {
    pub projects: Vec<ProjectGroup>,
    pub last_refreshed_at: Option<DateTime<Local>>,
}

pub fn load_scan_cache(base_dir: &Path) -> Option<ScanCache> {
    let path = base_dir.join("scan_cache.json");
    let raw = fs::read_to_string(path).ok()?;
    let mut cache: ScanCache = serde_json::from_str(&raw).ok()?;
    for proj in &mut cache.projects {
        proj.files.retain(|f| f.path.exists());
    }
    cache.projects.retain(|p| !p.files.is_empty());
    Some(cache)
}

pub fn save_scan_cache(
    base_dir: &Path,
    projects: &[ProjectGroup],
    last_refreshed_at: Option<DateTime<Local>>,
) {
    let _ = fs::create_dir_all(base_dir);
    let path = base_dir.join("scan_cache.json");
    let cache = ScanCache {
        projects: projects.to_vec(),
        last_refreshed_at,
    };
    if let Ok(json) = serde_json::to_string_pretty(&cache) {
        let _ = fs::write(path, json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn scans_deeply_groups_by_git_root_and_respects_ignore() {
        let root = tempdir().unwrap();
        let repo = root.path().join("my-app");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(repo.join("apps/web")).unwrap();
        fs::create_dir_all(repo.join("node_modules/pkg")).unwrap();

        fs::write(repo.join(".env"), "A=1\n").unwrap();
        fs::write(repo.join("apps/web/.env.local"), "B=2\n").unwrap();
        fs::write(repo.join("node_modules/pkg/.env"), "IGNORED=1\n").unwrap();
        fs::write(repo.join(".env.bak"), "BAK=1\n").unwrap();

        let standalone = root.path().join("scripts");
        fs::create_dir_all(&standalone).unwrap();
        fs::write(standalone.join(".env"), "C=3\n").unwrap();

        let ignore_txt = "node_modules/\n.git/\n*.bak\n";
        let include_txt = ".env\n.env.*\n";
        let res = scan_workspace(&[root.path().to_path_buf()], ignore_txt, include_txt);

        assert_eq!(res.total_files, 3);
        assert_eq!(res.projects.len(), 2);

        let app_proj = res.projects.iter().find(|p| p.name == "my-app").unwrap();
        assert_eq!(app_proj.files.len(), 2);

        let scripts_proj = res.projects.iter().find(|p| p.name == "scripts").unwrap();
        assert_eq!(scripts_proj.files.len(), 1);
    }

    #[test]
    fn groups_sibling_non_git_dirs_separately_and_caches_git_roots() {
        let root = tempdir().unwrap();
        let dir_a = root.path().join("group/a");
        let dir_b = root.path().join("group/b");
        fs::create_dir_all(&dir_a).unwrap();
        fs::create_dir_all(&dir_b).unwrap();
        fs::write(dir_a.join(".env"), "A=1\n").unwrap();
        fs::write(dir_b.join(".env"), "B=2\n").unwrap();

        let repo = root.path().join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(repo.join("services/api")).unwrap();
        fs::create_dir_all(repo.join("services/worker")).unwrap();
        fs::write(repo.join("services/api/.env"), "API=1\n").unwrap();
        fs::write(repo.join("services/worker/.env"), "WORKER=1\n").unwrap();

        let res = scan_workspace(&[root.path().to_path_buf()], ".git/\n", ".env\n");
        assert_eq!(res.total_files, 4);
        assert_eq!(res.projects.len(), 3);

        let repo_proj = res.projects.iter().find(|p| p.name == "repo").unwrap();
        assert_eq!(repo_proj.files.len(), 2);
    }
}
