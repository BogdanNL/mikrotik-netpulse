use super::*;
use crate::db::{Buffer, Sample, open};
use chrono_tz::Europe::Amsterdam;
use std::sync::Arc;

fn at(day: &str) -> i64 {
    midnight(Amsterdam, day.parse().unwrap()).unwrap()
}
fn sample(t: i64, rx: u64, tx: u64) -> Sample {
    Sample {
        at: t,
        bytes: [rx, tx],
        source: "wan".into(),
        running: true,
        uptime: t / 1000,
    }
}
fn fixture(samples: &[Sample]) -> Connection {
    let mut conn = open(":memory:").unwrap();
    let mut buffer = Buffer::default();
    for s in samples {
        buffer.push(s.clone(), 10000).unwrap();
    }
    buffer.flush(&mut conn).unwrap();
    conn
}
fn query(conn: &Connection, now: i64, q: Range) -> Value {
    let app = test_app();
    data(conn, &app, q, now).unwrap()
}
fn test_app() -> App {
    App {
        path: "".into(),
        wan: "test".into(),
        zone: Amsterdam,
        step: 10000,
        status: Arc::new(1.into()),
        buffer: Arc::default(),
    }
}
fn inspect(samples: &[Sample]) -> Value {
    query(
        &fixture(samples),
        samples.last().unwrap().at,
        Range::default(),
    )
}
#[test]
fn baseline_rates_and_duration() {
    let t = at("2026-03-01");
    let first = sample(t, 500, 500);
    let v = inspect(std::slice::from_ref(&first));
    assert_eq!(v["total"], json!([null, null]));
    for (seconds, down, up) in [(10, 100., 20.), (20, 50., 10.)] {
        let result = inspect(&[
            first.clone(),
            sample(t + 1000 * seconds, 125000500, 25000500),
        ]);
        assert_eq!(result["speed"], json!([down, up]));
        assert_eq!(result["today"], json!([125000000, 25000000]));
    }
}
#[test]
fn split_and_clip_without_rounding_loss() {
    let t = at("2026-04-04");
    let conn = fixture(&[sample(t - 5000, 0, 0), sample(t + 5000, 10000000, 7)]);
    let all = query(&conn, t + 5000, Range::default());
    assert_eq!(all["days"][1]["bytes"], json!([5000000, 3]));
    assert_eq!(all["days"][0]["bytes"], json!([5000000, 4]));
    assert_eq!(all["total"], json!([10000000, 7]));
    let clipped = query(
        &conn,
        t + 5000,
        Range {
            start: Some(t - 2000),
            end: Some(t + 2000),
            ..Default::default()
        },
    );
    assert_eq!(clipped["total"][0], 4000000);
    assert_eq!(clipped["days"][0]["clipped"], true);
}
#[test]
fn daylight_saving() {
    for (d, hours) in [("2026-03-29", 23), ("2026-10-25", 25)] {
        let t = at(d);
        let day = d.parse().unwrap();
        let r = query(
            &fixture(&[sample(t, 0, 0)]),
            t + 2 * DAY,
            Range {
                from: Some(day),
                to: Some(day),
                ..Default::default()
            },
        );
        assert_eq!(r["b"].as_i64().unwrap() - t, hours * 3600000);
    }
}
#[test]
fn reset_reboot_switch_and_duplicates() {
    let t = at("2026-03-03");
    let a = sample(t, 500, 500);
    let b = sample(t + 10000, 300, 1000);
    assert_eq!(
        inspect(&[a.clone(), b.clone()])["total"],
        json!([null, 500])
    );
    let mut c = sample(t + 20000, 1000, 2000);
    c.uptime = 5;
    let mut d = sample(t + 30000, 3000, 4000);
    d.source = "other".into();
    d.uptime = 15;
    let db = fixture(&[a, b, c, d.clone()]);
    assert!(Buffer::load(&db).unwrap().push(d.clone(), 10000).is_err());
    assert_eq!(
        query(&db, d.at, Range::default())["total"],
        json!([null, 500])
    );
}
#[test]
fn stale_and_zero() {
    let t = at("2026-03-03");
    let db = fixture(&[sample(t, 0, 0), sample(t + 10000, 0, 0)]);
    assert_eq!(
        query(&db, t + 10000, Range::default())["speed"],
        json!([0., 0.])
    );
    let result = query(&db, t + 41000, Range::default());
    assert!(result["speed"].is_null());
    assert_eq!(result["stale"], true);
    assert_eq!(result["total"], json!([0, 0]));
}
#[test]
fn gaps_in_day_and_across_midnight() {
    let t = at("2026-03-04");
    for (start, cross) in [(t, false), (t - 20000, true)] {
        let summary = inspect(&[sample(start, 0, 0), sample(start + 40000, 10, 20)]);
        assert_eq!(summary["points"][0]["v"], json!([null, null]));
        for day in summary["days"].as_array().unwrap() {
            assert_eq!(day["partial"], true);
        }
        if cross {
            assert_eq!(summary["total"], json!([null, null]));
            assert_eq!(summary["gaps"][0]["bytes"], json!([10, 20]));
        } else {
            assert_eq!(summary["total"], json!([10, 20]));
            assert_eq!(summary["gaps"], json!([]));
        }
    }
}
#[test]
fn month_keeps_peak_and_exact_totals() {
    let t = at("2026-04-01");
    let db = fixture(&[sample(t, 0, 0)]);
    db.execute("WITH RECURSIVE ticks(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM ticks WHERE i<259200)
 INSERT INTO samples SELECT ?1+i*10000,'wan',i+CASE WHEN i>=11111 THEN 124999999 ELSE 0 END,i,?1/1000+i*10,1,?1+(i-1)*10000,CASE WHEN i=11111 THEN 125000000 ELSE 1 END,1,'ok' FROM ticks",[t]).unwrap();
    let v = query(
        &db,
        t + 30 * DAY,
        Range {
            width: Some(640),
            ..Default::default()
        },
    );
    let pts = v["points"].as_array().unwrap();
    assert!(pts.len() <= 320);
    assert!(
        pts.iter()
            .any(|p| p["v"][0] == 100. && p["avg"][0].as_f64().unwrap() < 1.)
    );
    assert_eq!(v["total"], json!([125259199, 259200]));
    assert_eq!(v["days"].as_array().unwrap().len(), 30);
    assert!(
        v["days"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["partial"] == false)
    );
}

fn count(db: &Connection) -> i64 {
    db.query_row("SELECT count(*) FROM samples", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn live_reports_match_committed_batches_and_restart() {
    let t = at("2026-03-04") - 155_000;
    let app = test_app();
    let mut db = fixture(&[]);
    let mut all = Vec::new();
    for batch in 0..2 {
        // The second batch starts with the persisted counter, as on restart.
        let mut buffer = app.buffer.blocking_lock();
        *buffer = Buffer::load(&db).unwrap();
        for n in batch * 30..(batch + 1) * 30 {
            let s = sample(
                t + n * 10000,
                9007199254740993 + n as u64 * 125000000,
                n as u64 * 25000000,
            );
            buffer.push(s.clone(), app.step).unwrap();
            all.push(s);
        }
        drop(buffer);
        let now = all.last().unwrap().at;
        let before = data(&db, &app, Range::default(), now).unwrap();
        assert_eq!(before, inspect(&all));
        assert_eq!(before["speed"], json!([100., 20.]));
        assert_eq!(before["total"][0], (all.len() - 1) as u64 * 125000000);
        assert_eq!(count(&db), batch * 30);
        let mut buffer = app.buffer.blocking_lock();
        buffer.flush(&mut db).unwrap();
        buffer.flush(&mut db).unwrap();
        drop(buffer);
        assert_eq!(count(&db), (batch + 1) * 30);
        assert_eq!(before, data(&db, &app, Range::default(), now).unwrap());
    }
}

#[test]
fn failed_batch_rolls_back_and_retries_without_losing_readings() {
    let t = at("2026-04-04");
    let app = test_app();
    let mut db = fixture(&[]);
    db.execute_batch(
        "CREATE TRIGGER fail_second BEFORE INSERT ON samples
        WHEN NEW.previous IS NOT NULL BEGIN SELECT RAISE(ABORT,'simulated failure'); END;",
    )
    .unwrap();
    {
        let mut buffer = app.buffer.blocking_lock();
        buffer.push(sample(t, 0, 0), app.step).unwrap();
        buffer.push(sample(t + 10000, 100, 20), app.step).unwrap();
        assert!(buffer.flush(&mut db).is_err());
        assert_eq!(count(&db), 0);
        buffer.push(sample(t + 20000, 200, 30), app.step).unwrap();
    }
    let report = data(&db, &app, Range::default(), t + 20000).unwrap();
    assert_eq!(report["total"], json!([200, 30]));
    assert_eq!(report["status"], 4);
    db.execute_batch("DROP TRIGGER fail_second").unwrap();
    app.buffer.blocking_lock().flush(&mut db).unwrap();
    assert_eq!(count(&db), 3);
    let report = data(&db, &app, Range::default(), t + 20000).unwrap();
    assert_eq!(report["total"], json!([200, 30]));
    assert_eq!(report["status"], 1);
}

#[test]
fn gap_across_midnight_and_reset_survive_flush() {
    let t = at("2026-04-04");
    let app = test_app();
    let mut db = fixture(&[sample(t - 30000, 10, 20)]);
    {
        let mut buffer = app.buffer.blocking_lock();
        *buffer = Buffer::load(&db).unwrap();
        buffer.push(sample(t + 10000, 110, 220), app.step).unwrap();
        buffer.push(sample(t + 20000, 0, 240), app.step).unwrap();
    }
    let now = t + 20000;
    let before = data(&db, &app, Range::default(), now).unwrap();
    assert_eq!(before["gaps"][0]["bytes"], json!([100, 200]));
    assert_eq!(before["total"], json!([null, 20]));
    app.buffer.blocking_lock().flush(&mut db).unwrap();
    assert_eq!(before, data(&db, &app, Range::default(), now).unwrap());
}
