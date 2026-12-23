use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, Row, params};

#[derive(Debug, Clone)]
pub struct Sample {
    pub at: i64,
    pub source: String,
    pub bytes: [u64; 2],
    pub uptime: i64,
    pub running: bool,
}

pub type Traffic = [Option<u64>; 2];
pub fn counts(row: &Row<'_>, offset: usize) -> Result<Traffic> {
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

pub fn save(db: &mut Connection, s: &Sample, step: i64) -> Result<()> {
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let prev = tx
        .query_row(
            "SELECT at,source,rx,tx,uptime,running FROM samples ORDER BY at DESC LIMIT 1",
            [],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, bool>(5)?,
                ))
            },
        )
        .optional()?;
    let mut delta = [None, None];
    let mut quality = "baseline";
    let mut previous = None;
    if let Some((at, source, rx, tx, uptime, running)) = prev {
        let elapsed = s.at - at;
        ensure!(elapsed > 0, "clock did not advance");
        // A restart within the same uptime second must not lose the next delta.
        if source == s.source && elapsed < 1000 && running && s.running {
            return Ok(());
        }
        previous = Some(at);
        let advance = s.uptime - uptime;
        quality = if source != s.source {
            "source"
        } else if !running || !s.running {
            "down"
        } else if advance <= 0 || (advance * 1000 - elapsed).abs() > 2000 {
            "uptime"
        } else {
            delta = [
                s.bytes[0].checked_sub(rx.parse()?),
                s.bytes[1].checked_sub(tx.parse()?),
            ];
            if elapsed > 3 * step {
                "gap"
            } else if delta.contains(&None) {
                "reset"
            } else {
                "ok"
            }
        };
    }
    tx.execute("INSERT INTO samples(at,source,rx,tx,uptime,running,previous,down,up,quality) VALUES(?,?,?,?,?,?,?,?,?,?)",
        params![s.at,s.source,s.bytes[0].to_string(),s.bytes[1].to_string(),s.uptime,s.running,previous,delta[0].map(|n|n.to_string()),delta[1].map(|n|n.to_string()),quality])?;
    tx.commit()?;
    Ok(())
}
