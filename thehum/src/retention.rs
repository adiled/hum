use anyhow::{Context, Result};
use chrono::{Duration, NaiveDate, Utc};

use crate::{RetentionMode, TheHum, read};

#[derive(Debug, Clone, Default)]
pub struct RetentionReport {
    pub removed_files: u32,
    pub kept_files: u32,
}

impl TheHum {
    pub fn enforce_retention(&self) -> Result<RetentionReport> {
        match self.cfg().mode {
            RetentionMode::Archive => Ok(RetentionReport::default()),
            RetentionMode::Rolling => self.let_go_of_days_older_than(self.cfg().days),
        }
    }

    fn let_go_of_days_older_than(&self, days: u32) -> Result<RetentionReport> {
        let cutoff = (Utc::now() - Duration::days(days as i64)).date_naive();
        let mut report = RetentionReport::default();
        for path in read::day_files(self.dir())? {
            let Some(day) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
            else {
                continue;
            };
            if day < cutoff {
                std::fs::remove_file(&path).with_context(|| format!("remove {}", path.display()))?;
                report.removed_files += 1;
            } else {
                report.kept_files += 1;
            }
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;
    use ed25519_dalek::SigningKey;
    use rand::rngs::OsRng;
    use tempfile::TempDir;

    fn with_days(mode: RetentionMode) -> (TempDir, TheHum) {
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("2020-01-01.ndjson"), "").unwrap();
        std::fs::write(tmp.path().join("2020-01-02.ndjson"), "").unwrap();
        let today = Utc::now().format("%Y-%m-%d").to_string();
        std::fs::write(tmp.path().join(format!("{today}.ndjson")), "").unwrap();
        let cfg = Config { mode, days: 7, ..Default::default() };
        let t = TheHum::open(tmp.path(), SigningKey::generate(&mut OsRng), cfg).unwrap();
        (tmp, t)
    }

    #[test]
    fn archive_holds_every_day() {
        let (_tmp, t) = with_days(RetentionMode::Archive);
        assert_eq!(t.enforce_retention().unwrap().removed_files, 0);
        assert_eq!(read::day_files(t.dir()).unwrap().len(), 3);
    }

    #[test]
    fn rolling_lets_go_of_old_days() {
        let (_tmp, t) = with_days(RetentionMode::Rolling);
        let r = t.enforce_retention().unwrap();
        assert_eq!((r.removed_files, r.kept_files), (2, 1));
    }
}
