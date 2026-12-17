use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_LINE_ID: AtomicU64 = AtomicU64::new(1);

pub fn next_id() -> u64 {
    NEXT_LINE_ID.fetch_add(1, Ordering::Relaxed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteStyle {
    None,
    Single,
    Double,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvLine {
    Pair {
        id: u64,
        key: String,
        value: String,
        quote: QuoteStyle,
        exported: bool,
    },
    Comment(String),
    Blank,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvDocument {
    pub path: PathBuf,
    pub lines: Vec<EnvLine>,
}

impl EnvDocument {
    pub fn parse(path: PathBuf, raw: &str) -> Self {
        let mut lines = Vec::new();
        for raw_line in raw.lines() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() {
                lines.push(EnvLine::Blank);
                continue;
            }
            if trimmed.starts_with('#') {
                lines.push(EnvLine::Comment(raw_line.to_string()));
                continue;
            }
            let (exported, rest) = if let Some(after) = trimmed.strip_prefix("export ") {
                (true, after.trim_start())
            } else {
                (false, trimmed)
            };
            if let Some((k, v)) = rest.split_once('=') {
                let key = k.trim().to_string();
                let v_trim = v.trim();
                let (value, quote) = if v_trim.len() >= 2
                    && v_trim.starts_with('"')
                    && v_trim.ends_with('"')
                {
                    (v_trim[1..v_trim.len() - 1].to_string(), QuoteStyle::Double)
                } else if v_trim.len() >= 2
                    && v_trim.starts_with('\'')
                    && v_trim.ends_with('\'')
                {
                    (v_trim[1..v_trim.len() - 1].to_string(), QuoteStyle::Single)
                } else {
                    (v_trim.to_string(), QuoteStyle::None)
                };
                lines.push(EnvLine::Pair {
                    id: next_id(),
                    key,
                    value,
                    quote,
                    exported,
                });
            } else {
                lines.push(EnvLine::Comment(raw_line.to_string()));
            }
        }
        Self { path, lines }
    }

    pub fn serialize(&self) -> String {
        let mut out = String::new();
        for line in &self.lines {
            match line {
                EnvLine::Blank => out.push('\n'),
                EnvLine::Comment(c) => {
                    out.push_str(c);
                    out.push('\n');
                }
                EnvLine::Pair {
                    key,
                    value,
                    quote,
                    exported,
                    ..
                } => {
                    if *exported {
                        out.push_str("export ");
                    }
                    out.push_str(key);
                    out.push('=');
                    match quote {
                        QuoteStyle::None => out.push_str(value),
                        QuoteStyle::Single => {
                            out.push('\'');
                            out.push_str(value);
                            out.push('\'');
                        }
                        QuoteStyle::Double => {
                            out.push('"');
                            out.push_str(value);
                            out.push('"');
                        }
                    }
                    out.push('\n');
                }
            }
        }
        out
    }

    pub fn pairs(&self) -> Vec<(usize, u64, &str, &str)> {
        self.lines
            .iter()
            .enumerate()
            .filter_map(|(idx, l)| match l {
                EnvLine::Pair { id, key, value, .. } => {
                    Some((idx, *id, key.as_str(), value.as_str()))
                }
                _ => None,
            })
            .collect()
    }

    pub fn set_pair_value(&mut self, key: &str, new_value: String) -> bool {
        for line in &mut self.lines {
            if let EnvLine::Pair {
                key: k,
                value,
                quote,
                ..
            } = line
            {
                if k == key {
                    *value = new_value;
                    if *quote == QuoteStyle::None && (value.contains(' ') || value.contains('#')) {
                        *quote = QuoteStyle::Double;
                    }
                    return true;
                }
            }
        }
        false
    }

    pub fn upsert_pair(&mut self, key: String, value: String) {
        if !self.set_pair_value(&key, value.clone()) {
            let quote = if value.contains(' ') || value.contains('#') {
                QuoteStyle::Double
            } else {
                QuoteStyle::None
            };
            self.lines.push(EnvLine::Pair {
                id: next_id(),
                key,
                value,
                quote,
                exported: false,
            });
        }
    }
}

pub fn validate_env_filename(filename: &str) -> io::Result<()> {
    let name = filename.trim();
    if name.is_empty()
        || !name.starts_with(".env")
        || name.contains('/')
        || name.contains('\\')
        || name == "."
        || name == ".."
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Filename must start with .env and contain no path separators",
        ));
    }
    Ok(())
}

pub fn create_env_file(dir: &Path, filename: &str) -> io::Result<PathBuf> {
    let name = filename.trim();
    validate_env_filename(name)?;
    let target = dir.join(name);
    if target.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "File already exists",
        ));
    }
    fs::write(&target, "")?;
    Ok(target)
}

pub fn rename_env_file(old_path: &Path, new_filename: &str) -> io::Result<PathBuf> {
    let name = new_filename.trim();
    validate_env_filename(name)?;
    let parent = old_path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "Missing parent directory")
    })?;
    let new_path = parent.join(name);
    if new_path.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Target filename already exists",
        ));
    }
    fs::rename(old_path, &new_path)?;
    Ok(new_path)
}

pub fn delete_env_file(path: &Path) -> io::Result<()> {
    fs::remove_file(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn parses_and_serializes_losslessly() {
        let raw = "\
# Database config
DATABASE_URL=postgres://u:p@h/db?sslmode=require

export API_KEY=\"sk-123 # keep\"
SINGLE='hello world'
EMPTY=
";
        let doc = EnvDocument::parse(PathBuf::from("/tmp/.env"), raw);
        let pairs = doc.pairs();
        assert_eq!(pairs.len(), 4);
        assert_eq!(pairs[0].2, "DATABASE_URL");
        assert_eq!(pairs[0].3, "postgres://u:p@h/db?sslmode=require");
        assert_eq!(pairs[1].2, "API_KEY");
        assert_eq!(pairs[1].3, "sk-123 # keep");
        assert_eq!(pairs[2].2, "SINGLE");
        assert_eq!(pairs[2].3, "hello world");
        assert_eq!(pairs[3].2, "EMPTY");
        assert_eq!(pairs[3].3, "");

        let out = doc.serialize();
        assert_eq!(out, raw);
    }

    #[test]
    fn creates_renames_and_deletes_env_files_with_validation() {
        let dir = tempdir().unwrap();

        assert!(create_env_file(dir.path(), "notenv.txt").is_err());
        assert!(create_env_file(dir.path(), ".env/sub").is_err());

        let created = create_env_file(dir.path(), ".env.local").unwrap();
        assert!(created.exists());
        assert!(create_env_file(dir.path(), ".env.local").is_err());

        let renamed = rename_env_file(&created, ".env.staging").unwrap();
        assert!(!created.exists());
        assert!(renamed.exists());

        delete_env_file(&renamed).unwrap();
        assert!(!renamed.exists());
    }
}
