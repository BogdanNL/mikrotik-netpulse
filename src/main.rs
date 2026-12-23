mod db;
mod report;
mod router;
use anyhow::{Result, ensure};
use axum::{
    Json, Router,
    extract::{Query, State},
    http::{StatusCode, header},
    response::Html,
    routing::get,
};
use chrono_tz::Tz;
use rusqlite::Connection;
use std::{
    env,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::Duration,
};
use tokio::{net::TcpListener, signal, task, time};

#[derive(Clone)]
struct App {
    path: String,
    zone: Tz,
    wan: String,
    step: i64,
    status: Arc<AtomicU8>,
}
async fn history(
    State(app): State<App>,
    Query(q): Query<report::Range>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    task::spawn_blocking(move || {
        let mut db =
            Connection::open_with_flags(&app.path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let tx = db.transaction()?;
        report::data(&tx, &app, q, chrono::Utc::now().timestamp_millis())
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map(Json)
    .map_err(|_| StatusCode::BAD_REQUEST)
}

async fn collect(app: App, router: router::Router, mut db: Connection) {
    let step = Duration::from_millis(app.step as u64);
    let mut retry = step;
    loop {
        let started = time::Instant::now();
        let status = match router.poll().await {
            Ok(s) => match db::save(&mut db, &s, app.step) {
                Ok(_) => {
                    if s.running {
                        1
                    } else {
                        2
                    }
                }
                Err(_) => 4,
            },
            Err(_) => 3,
        };
        if app.status.swap(status, Ordering::Relaxed) != status {
            eprintln!(
                "{}",
                match status {
                    1 => "Сбор работает",
                    2 => "WAN неактивен",
                    3 => "Ошибка HTTPS REST или формата ответа",
                    _ => "Ошибка записи или времени",
                }
            );
        }
        if status >= 3 {
            time::sleep(retry).await;
            retry = (retry * 2).min(step.max(Duration::from_secs(60)));
        } else {
            retry = step;
            time::sleep_until(started + step).await;
        }
    }
}

async fn shutdown() {
    let mut term = signal::unix::signal(signal::unix::SignalKind::terminate()).expect("SIGTERM");
    tokio::select! {_=signal::ctrl_c()=>(),_=term.recv()=>()}
}

#[tokio::main]
async fn main() -> Result<()> {
    let seconds = env::var("POLL_SECONDS")
        .unwrap_or("10".into())
        .parse::<i64>()?;
    ensure!((2..=3600).contains(&seconds));
    let app = App {
        path: env::var("DB_PATH").unwrap_or_else(|_| "stats.sqlite".into()),
        wan: env::var("WAN")?,
        zone: env::var("TIME_ZONE")?.parse()?,
        step: seconds * 1000,
        status: Arc::default(),
    };
    let router = router::Router::new(app.wan.clone())?;
    let db = db::open(&app.path)?;
    let listener = TcpListener::bind(env::var("LISTEN").unwrap_or("127.0.0.1:8080".into())).await?;
    let collector = tokio::spawn(collect(app.clone(), router, db));
    let routes = Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../web/index.html")) }),
        )
        .route(
            "/app.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "application/javascript")],
                    include_str!("../web/app.js"),
                )
            }),
        )
        .route(
            "/i18n.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "application/javascript")],
                    include_str!("../web/i18n.js"),
                )
            }),
        )
        .route(
            "/style.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css")],
                    include_str!("../web/style.css"),
                )
            }),
        )
        .route("/health", get(|| async { "ok" }))
        .route("/api/history", get(history))
        .with_state(app);
    axum::serve(listener, routes)
        .with_graceful_shutdown(shutdown())
        .await?;
    collector.abort();
    let _ = collector.await;
    Ok(())
}
