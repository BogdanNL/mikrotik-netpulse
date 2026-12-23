use crate::{
    App,
    db::{Interval, Traffic},
};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, NaiveDate, TimeZone};
use chrono_tz::Tz;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::atomic::Ordering;

const DAY: i64 = 86400000;
#[derive(Default, Deserialize)]
pub struct Range {
    pub start: Option<i64>,
    pub end: Option<i64>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub span: Option<i64>,
    pub width: Option<usize>,
}
fn date(zone: Tz, at: i64) -> NaiveDate {
    DateTime::from_timestamp_millis(at)
        .unwrap()
        .with_timezone(&zone)
        .date_naive()
}
fn midnight(zone: Tz, d: NaiveDate) -> Result<i64> {
    let t = d.and_hms_opt(0, 0, 0).unwrap();
    // Some zones skip local midnight during a clock change.
    for m in 0..=1440 {
        if let Some(first) = zone
            .from_local_datetime(&(t + chrono::Duration::minutes(m)))
            .earliest()
        {
            return Ok(first.timestamp_millis());
        }
    }
    anyhow::bail!("local day")
}

#[derive(Serialize, Debug)]
struct Day {
    date: NaiveDate,
    bytes: Traffic,
    partial: bool,
    today: bool,
    clipped: bool,
    #[serde(skip)]
    start: i64,
    #[serde(skip)]
    end: i64,
}
impl Day {
    fn new(
        zone: Tz,
        d: NaiveDate,
        today: NaiveDate,
        a: i64,
        b: i64,
        first: i64,
        last: i64,
    ) -> Result<Self> {
        let start = midnight(zone, d)?;
        let end = midnight(zone, d.succ_opt().context("date")?)?;
        Ok(Self {
            date: d,
            bytes: [None, None],
            partial: first > start || (last < end && d != today),
            today: d == today,
            clipped: a > start || (b < end && d != today),
            start,
            end,
        })
    }
}

#[derive(Default, Serialize, Clone)]
struct Point {
    l: i64,
    r: i64,
    v: [Option<f64>; 2],
    avg: [Option<f64>; 2],
    cut: [bool; 2],
    #[serde(skip)]
    duration: [i64; 2],
}
fn rates(bytes: Traffic, ms: i64) -> [Option<f64>; 2] {
    bytes.map(|b| b.map(|x| x as f64 * 8.0 / ms as f64 / 1000.0))
}

#[derive(Default)]
struct Summary {
    days: Vec<Day>,
    points: Vec<Point>,
    gaps: Vec<Value>,
    total: Traffic,
}

fn add(values: &mut Traffic, k: usize, n: u64) {
    *values[k].get_or_insert(0) += n;
}

struct History<'a> {
    db: &'a Connection,
    pending: Vec<Interval>,
}

fn summarize(
    history: &History<'_>,
    zone: Tz,
    today: NaiveDate,
    first: i64,
    last: i64,
    range: (i64, i64),
    width: usize,
) -> Result<Summary> {
    let (a, b) = range;
    let mut out = Summary::default();
    let mut day = date(zone, a.max(first));
    while day <= date(zone, (b - 1).min(last)) && first < b && last >= a {
        out.days
            .push(Day::new(zone, day, today, a, b, first, last)?);
        day = day.succ_opt().context("date")?;
    }
    if out.days.is_empty() {
        return Ok(out);
    }
    let start = a.max(first);
    let size = ((b - start + width as i64 - 1) / width as i64).max(1);
    let mut bucket = -1;
    let mut index = 0;
    let mut stmt = history.db.prepare(
        "SELECT previous,at,down,up,quality FROM samples WHERE at>?1
         AND at<=coalesce((SELECT min(at) FROM samples WHERE at>=?2),?2)
         AND previous IS NOT NULL ORDER BY at",
    )?;
    let disk = stmt.query_and_then([a, b], Interval::from_row)?;
    let memory = history.pending.iter().copied().map(Ok);
    for row in disk.chain(memory) {
        let Interval {
            previous,
            at: t,
            delta,
            gap,
        } = row?;
        let Some(p) = previous else { continue };
        if p >= b {
            break;
        }
        let l = p.max(a);
        let r = t.min(b);
        if r <= l {
            continue;
        }
        let key = (l - start) / size;
        if key != bucket {
            out.points.push(Point {
                l,
                ..Default::default()
            });
            bucket = key;
        }
        let point = out.points.last_mut().unwrap();
        point.r = r;
        for (k, v) in rates(delta, t - p).into_iter().enumerate() {
            if let Some(speed) = v.filter(|_| !gap) {
                point.v[k] = Some(point.v[k].unwrap_or(0.0).max(speed));
                point.duration[k] += r - l;
                let avg = point.avg[k].get_or_insert(0.);
                *avg += (speed - *avg) * (r - l) as f64 / point.duration[k] as f64;
            } else {
                point.cut[k] = true;
            }
        }
        let separate = gap && (date(zone, p) != date(zone, t - 1) || p < a || t > b);
        if separate && delta.iter().any(Option::is_some) {
            out.gaps.push(json!({"l":p,"r":t,"bytes":delta}));
        }
        while index + 1 < out.days.len() && out.days[index].end <= l {
            index += 1;
        }
        for day in &mut out.days[index..] {
            if day.start >= r {
                break;
            }
            day.partial |= gap || delta.contains(&None);
            if separate {
                continue;
            }
            // Subtract cumulative integer shares to keep every byte, including rounding remainders.
            for (k, bytes) in delta.into_iter().enumerate() {
                if let Some(n) = bytes {
                    let share = |x: i64| (n as u128 * (x - p) as u128 / (t - p) as u128) as u64;
                    let part = share(r.min(day.end)) - share(l.max(day.start));
                    add(&mut day.bytes, k, part);
                    add(&mut out.total, k, part);
                }
            }
        }
    }
    out.days.reverse();
    Ok(out)
}

pub fn data(db: &Connection, app: &App, q: Range, now: i64) -> Result<Value> {
    let zone = app.zone;
    let today = date(zone, now);
    let (a, b) = match (q.from, q.to, q.start, q.end) {
        (Some(from), Some(to), None, None) => (
            midnight(zone, from)?,
            midnight(zone, to.succ_opt().context("date")?)?.min(now),
        ),
        (None, None, Some(start), Some(end)) => (start, end.min(now)),
        (None, None, None, None) => (
            now.checked_sub(q.span.unwrap_or(30 * DAY))
                .context("span")?,
            now,
        ),
        _ => anyhow::bail!("range"),
    };
    ensure!(a >= 0 && a < b);
    let width = (q.width.unwrap_or(1200) / 2).clamp(100, 2000);
    // The first SELECT pins the WAL read snapshot. Copy the RAM tail under
    // the same lock as commit + clear, then release it before scanning history.
    let (first, history, status) = {
        let buffer = app.buffer.blocking_lock();
        let first: Option<i64> = db.query_row("SELECT min(at) FROM samples", [], |r| r.get(0))?;
        let pending = buffer.intervals();
        let first = first.or_else(|| pending.first().map(|s| s.at));
        let status = if buffer.write_failed {
            4
        } else {
            app.status.load(Ordering::Relaxed)
        };
        (first, History { db, pending }, status)
    };
    let mut stmt =
        db.prepare("SELECT previous,at,down,up,quality FROM samples ORDER BY at DESC LIMIT 44")?;
    let disk = stmt.query_and_then([], Interval::from_row)?;
    let memory = history.pending.iter().rev().copied().map(Ok);
    let mut recent = vec![];
    let mut last = None;
    for row in memory.chain(disk).take(44) {
        let interval = row?;
        last.get_or_insert(interval.at);
        let speed = match interval.previous {
            Some(p) if !interval.gap => rates(interval.delta, interval.at - p),
            _ => [None; 2],
        };
        recent.push(speed);
    }
    let stale = last.is_none_or(|t| now - t > 3 * app.step || t > now);
    let mut summary = Summary::default();
    let mut current = Summary::default();
    if let (Some(first), Some(last)) = (first, last) {
        summary = summarize(&history, zone, today, first, last, (a, b), width)?;
        current = summarize(
            &history,
            zone,
            today,
            first,
            last,
            (midnight(zone, today)?, now),
            44,
        )?;
        for day in &mut summary.days {
            if day.today {
                day.partial |= stale || status >= 2;
                day.clipped |= b < last;
            }
        }
    }
    let speed = if stale || status != 1 {
        None
    } else {
        recent.first().copied()
    };
    recent.reverse();
    Ok(json!({
        "wan":app.wan,"zone":zone.name(),"step":app.step,"status":status,"stale":stale,
        "first":first,"last":last,"now":now,"a":a,"b":b,"speed":speed,"recent":recent,
        "today":current.total,"spark":current.points,"days":summary.days,"points":summary.points,
        "total":summary.total,"gaps":summary.gaps
    }))
}

#[cfg(test)]
mod cases;
