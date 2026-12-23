use anyhow::{Result, ensure};
use rusqlite::{Connection, Row, params};

#[derive(Debug, Clone)]
pub struct Sample {
    pub at: i64,
    pub source: String,
    pub bytes: [u64; 2],
    pub uptime: i64,
    pub running: bool,
}

pub type Traffic = [Option<u64>; 2];
fn counts(row: &Row<'_>, offset: usize) -> Result<Traffic> {
    let read = |index: usize| {
        row.get::<_, Option<String>>(index)?
            .map(|s| s.parse::<u64>())
            .transpose()
            .map_err(anyhow::Error::from)
    };
    Ok([read(offset)?, read(offset + 1)?])
}

pub fn open(path: &str) -> Result<Connection> {
    let db = Connection::open(path)?;
    db.busy_timeout(std::time::Duration::from_secs(3))?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    match version {
        0 => db.execute_batch(include_str!("../migrations/001.sql"))?,
        1 => (),
        _ => anyhow::bail!("unknown schema version"),
    }
    Ok(db)
}

#[derive(Clone, Copy, Debug)]
pub struct Interval {
    pub previous: Option<i64>,
    pub at: i64,
    pub delta: Traffic,
    pub gap: bool,
}

impl Interval {
    pub fn from_row(row: &Row<'_>) -> Result<Self> {
        Ok(Self {
            previous: row.get(0)?,
            at: row.get(1)?,
            delta: counts(row, 2)?,
            gap: row.get_ref(4)?.as_str()? == "gap",
        })
    }
}

struct Pending {
    sample: Sample,
    interval: Interval,
    quality: &'static str,
}

// Even the longest flush interval at the fastest poll needs only 1,800 samples.
const MAX_PENDING: usize = 10_000;

#[derive(Default)]
pub struct Buffer {
    committed: Option<Sample>,
    pending: Vec<Pending>,
    pub write_failed: bool,
}

impl Buffer {
    pub fn load(db: &Connection) -> Result<Self> {
        let mut stmt = db.prepare(
            "SELECT at,source,rx,tx,uptime,running FROM samples ORDER BY at DESC LIMIT 1",
        )?;
        let mut rows = stmt.query([])?;
        let committed = if let Some(row) = rows.next()? {
            Some(Sample {
                at: row.get(0)?,
                source: row.get(1)?,
                bytes: [
                    row.get::<_, String>(2)?.parse()?,
                    row.get::<_, String>(3)?.parse()?,
                ],
                uptime: row.get(4)?,
                running: row.get(5)?,
            })
        } else {
            None
        };
        Ok(Self {
            committed,
            ..Self::default()
        })
    }

    pub fn intervals(&self) -> Vec<Interval> {
        self.pending.iter().map(|p| p.interval).collect()
    }

    pub fn push(&mut self, s: Sample, step: i64) -> Result<()> {
        // Bound memory during a prolonged disk failure. Never discard an accepted sample.
        ensure!(self.pending.len() < MAX_PENDING, "SQLite buffer full");
        let prev = self
            .pending
            .last()
            .map(|p| &p.sample)
            .or(self.committed.as_ref());
        let mut delta = [None, None];
        let quality = if let Some(p) = prev {
            let elapsed = s.at - p.at;
            ensure!(elapsed > 0, "clock did not advance");
            if p.source == s.source && elapsed < 1000 && p.running && s.running {
                return Ok(());
            }
            let advance = s.uptime - p.uptime;
            if p.source != s.source {
                "source"
            } else if !p.running || !s.running {
                "down"
            } else if advance <= 0 || (advance * 1000 - elapsed).abs() > 2000 {
                "uptime"
            } else {
                delta = [
                    s.bytes[0].checked_sub(p.bytes[0]),
                    s.bytes[1].checked_sub(p.bytes[1]),
                ];
                if elapsed > 3 * step {
                    "gap"
                } else if delta.contains(&None) {
                    "reset"
                } else {
                    "ok"
                }
            }
        } else {
            "baseline"
        };
        let interval = Interval {
            previous: prev.map(|p| p.at),
            at: s.at,
            delta,
            gap: quality == "gap",
        };
        self.pending.push(Pending {
            sample: s,
            interval,
            quality,
        });
        Ok(())
    }

    pub fn flush(&mut self, db: &mut Connection) -> Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let result = self.commit(db);
        self.write_failed = result.is_err();
        result
    }

    fn commit(&mut self, db: &mut Connection) -> Result<()> {
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let latest: Option<i64> =
            tx.query_row("SELECT max(at) FROM samples", [], |row| row.get(0))?;
        ensure!(
            latest == self.committed.as_ref().map(|s| s.at),
            "Unexpected second writer"
        );
        {
            let mut insert = tx.prepare(
                "INSERT INTO samples(at,source,rx,tx,uptime,running,previous,down,up,quality)
                 VALUES(?,?,?,?,?,?,?,?,?,?)",
            )?;
            for row in &self.pending {
                let s = &row.sample;
                let [down, up] = row.interval.delta.map(|n| n.map(|v| v.to_string()));
                insert.execute(params![
                    s.at,
                    s.source,
                    s.bytes[0].to_string(),
                    s.bytes[1].to_string(),
                    s.uptime,
                    s.running,
                    row.interval.previous,
                    down,
                    up,
                    row.quality
                ])?;
            }
        }
        tx.commit()?;
        self.committed = self.pending.pop().map(|p| p.sample);
        self.pending.clear();
        if self.write_failed {
            // Release the extra allocation after a storage outage.
            self.pending.shrink_to_fit();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(n: usize) -> Sample {
        Sample {
            at: n as i64 * 10_000,
            source: "a".repeat(64),
            bytes: [n as u64, n as u64 * 2],
            uptime: n as i64 * 10,
            running: true,
        }
    }

    #[test]
    fn buffer_stays_bounded_during_storage_failure_and_recovers() {
        let mut db = open(":memory:").unwrap();
        let mut buffer = Buffer::default();
        db.execute_batch("PRAGMA query_only=ON").unwrap();
        for n in 0..MAX_PENDING {
            buffer.push(reading(n), 10_000).unwrap();
            if n % 30 == 29 {
                assert!(buffer.flush(&mut db).is_err());
            }
        }
        let capacity = buffer.pending.capacity();
        for n in MAX_PENDING..2 * MAX_PENDING {
            assert!(buffer.push(reading(n), 10_000).is_err());
        }
        assert_eq!(buffer.pending.len(), MAX_PENDING);
        assert_eq!(buffer.pending.capacity(), capacity);
        db.execute_batch("PRAGMA query_only=OFF").unwrap();
        buffer.flush(&mut db).unwrap();
        assert_eq!(buffer.pending.capacity(), 0);
        assert!(!buffer.write_failed);
        let saved: usize = db
            .query_row("SELECT count(*) FROM samples", [], |r| r.get(0))
            .unwrap();
        assert_eq!(saved, MAX_PENDING);
        buffer.push(reading(2 * MAX_PENDING), 10_000).unwrap();
        assert!(buffer.pending[0].interval.gap);
    }

    #[test]
    fn successive_batches_reuse_the_same_space() {
        let mut db = open(":memory:").unwrap();
        let mut buffer = Buffer::default();
        let mut capacity = None;
        for batch in 0..1000 {
            for n in batch * 30..(batch + 1) * 30 {
                buffer.push(reading(n), 10_000).unwrap();
            }
            buffer.flush(&mut db).unwrap();
            assert!(buffer.pending.is_empty());
            assert_eq!(
                buffer.pending.capacity(),
                *capacity.get_or_insert(buffer.pending.capacity())
            );
            assert_eq!(
                buffer.committed.as_ref().unwrap().bytes[0],
                (batch * 30 + 29) as u64
            );
        }
    }
}
