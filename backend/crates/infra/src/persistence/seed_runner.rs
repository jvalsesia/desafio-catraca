use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use sqlx::PgPool;

/// Why the seed pipeline stopped. Every variant names the offending file or
/// directory, so the start command can show it.
#[derive(Debug, thiserror::Error)]
pub enum SeedError {
    #[error("cannot read seeds directory {dir}: {source}")]
    ReadDir {
        dir: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("cannot read seed file {file}: {source}")]
    ReadFile {
        file: String,
        #[source]
        source: std::io::Error,
    },
    #[error("seed file {file} failed: {source}")]
    Execute {
        file: String,
        #[source]
        source: sqlx::Error,
    },
}

/// What a run did, for the startup log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedReport {
    pub files_run: Vec<String>,
}

/// Runs every `*.sql` file of a directory, in lexical order, each in its own
/// transaction, and records it in `seed_history` within that transaction.
///
/// Files must be idempotent (`ON CONFLICT`): they run on every start.
pub struct SqlSeedRunner {
    pool: PgPool,
    dir: PathBuf,
}

const RECORD_RUN: &str = "INSERT INTO seed_history (name, checksum) VALUES ($1, $2) \
     ON CONFLICT (name) DO UPDATE \
     SET checksum = EXCLUDED.checksum, last_run_at = now(), run_count = seed_history.run_count + 1";

impl SqlSeedRunner {
    pub fn new(pool: PgPool, dir: impl Into<PathBuf>) -> Self {
        Self {
            pool,
            dir: dir.into(),
        }
    }

    pub async fn run(&self) -> Result<SeedReport, SeedError> {
        let files = list_seed_files(&self.dir).await?;
        let mut files_run = Vec::with_capacity(files.len());
        for (name, path) in files {
            let content =
                tokio::fs::read_to_string(&path)
                    .await
                    .map_err(|source| SeedError::ReadFile {
                        file: name.clone(),
                        source,
                    })?;
            self.run_file(&name, &content)
                .await
                .map_err(|source| SeedError::Execute {
                    file: name.clone(),
                    source,
                })?;
            tracing::info!(file = %name, "seed file applied");
            files_run.push(name);
        }
        Ok(SeedReport { files_run })
    }

    async fn run_file(&self, name: &str, content: &str) -> Result<(), sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::raw_sql(content).execute(&mut *tx).await?;
        sqlx::query(RECORD_RUN)
            .bind(name)
            .bind(sha256_hex(content))
            .execute(&mut *tx)
            .await?;
        tx.commit().await
    }
}

async fn list_seed_files(dir: &Path) -> Result<Vec<(String, PathBuf)>, SeedError> {
    let read_dir_error = |source| SeedError::ReadDir {
        dir: dir.to_path_buf(),
        source,
    };
    let mut entries = tokio::fs::read_dir(dir).await.map_err(read_dir_error)?;
    let mut files = Vec::new();
    while let Some(entry) = entries.next_entry().await.map_err(read_dir_error)? {
        let path = entry.path();
        let is_sql = path.extension().is_some_and(|ext| ext == "sql");
        if !is_sql || !path.is_file() {
            continue;
        }
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            files.push((name.to_owned(), path.clone()));
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

/// SHA-256 of the file content, lowercase hex.
pub fn sha256_hex(content: &str) -> String {
    let digest = Sha256::digest(content.as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_hex_matches_known_vector() {
        assert_eq!(
            sha256_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
