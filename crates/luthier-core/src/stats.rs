//! Words written per day, kept in `.luthier/stats.toml`.
//!
//! A writing day ends at 4am, so a late session still counts as "today".

use crate::{IoContext, Result, fsutil};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const FILE: &str = ".luthier/stats.toml";
const DAY_STARTS_AT_HOUR: i64 = 4;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    /// `YYYY-MM-DD` → words added that day.
    pub days: BTreeMap<String, u32>,
}

/// The current writing day.
pub fn today() -> Date {
    let now = jiff::ZonedDateTime::now();
    now.checked_sub(jiff::SignedDuration::from_hours(DAY_STARTS_AT_HOUR))
        .map(|t| t.date())
        .unwrap_or_else(|_| now.date())
}

pub fn key(date: Date) -> String {
    date.strftime("%Y-%m-%d").to_string()
}

fn path(root: &Path) -> PathBuf {
    root.join(FILE)
}

impl Stats {
    pub fn load(root: &Path) -> Self {
        std::fs::read_to_string(path(root))
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, root: &Path) -> Result<()> {
        let p = path(root);
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).ctx(|| format!("creating {}", dir.display()))?;
        }
        let text = toml::to_string_pretty(self)?;
        fsutil::write_atomic(&p, text.as_bytes())
    }

    pub fn add(&mut self, words: u32) {
        if words > 0 {
            *self.days.entry(key(today())).or_default() += words;
        }
    }

    pub fn on(&self, date: Date) -> u32 {
        self.days.get(&key(date)).copied().unwrap_or(0)
    }

    pub fn merge(&mut self, other: &Stats) {
        for (k, v) in &other.days {
            *self.days.entry(k.clone()).or_default() += v;
        }
    }

    /// Consecutive days with writing, ending today (or yesterday, if today
    /// has nothing yet).
    pub fn streak(&self) -> u32 {
        let mut day = today();
        if self.on(day) == 0 {
            match day.yesterday() {
                Ok(d) => day = d,
                Err(_) => return 0,
            }
        }
        let mut n = 0;
        while self.on(day) > 0 {
            n += 1;
            match day.yesterday() {
                Ok(d) => day = d,
                Err(_) => break,
            }
        }
        n
    }

    pub fn best_day(&self) -> Option<(String, u32)> {
        self.days.iter().max_by_key(|(_, v)| **v).map(|(k, v)| (k.clone(), *v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_save_load_streak() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = Stats::default();
        s.add(120);
        s.add(30);
        s.add(0);
        assert_eq!(s.on(today()), 150);
        let y = today().yesterday().unwrap();
        s.days.insert(key(y), 10);
        assert_eq!(s.streak(), 2);
        s.save(tmp.path()).unwrap();
        assert_eq!(Stats::load(tmp.path()), s);
        assert_eq!(s.best_day().unwrap().1, 150);
    }
}
