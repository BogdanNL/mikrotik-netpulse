use anyhow::{Context, Result, bail, ensure};
use chrono_tz::Tz;
use std::{env, fs};

pub struct Config {
    pub wan: String,
    pub zone: Tz,
    pub poll_seconds: i64,
    pub flush_seconds: u64,
    pub path: String,
    pub listen: String,
    pub router: RouterConfig,
}

pub struct RouterConfig {
    pub url: String,
    pub user: String,
    pub password: String,
    pub pin: String,
    pub ca: String,
}

fn setting(name: &str, default: &str) -> Result<String> {
    match env::var(name) {
        Ok(value) => Ok(value),
        Err(env::VarError::NotPresent) => Ok(default.into()),
        // Do not include the raw value from VarError::NotUnicode in logs.
        Err(_) => bail!("{name} must be valid UTF-8"),
    }
}

fn seconds(name: &str, default: &str, min: u64) -> Result<u64> {
    setting(name, default)?
        .parse()
        .ok()
        .filter(|n| (min..=3600).contains(n))
        .with_context(|| format!("{name} must be an integer between {min} and 3600"))
}

pub fn load() -> Result<Config> {
    let wan = setting("WAN", "")?;
    let zone = setting("TIME_ZONE", "")?;
    let url = setting("ROUTER_URL", "")?;
    let user = setting("ROUTER_USER", "")?;
    let mut password = setting("ROUTER_PASSWORD", "")?;
    let mut missing = Vec::new();
    for (name, value) in [
        ("ROUTER_URL", &url),
        ("ROUTER_USER", &user),
        ("WAN", &wan),
        ("TIME_ZONE", &zone),
    ] {
        if value.trim().is_empty() {
            missing.push(name);
        }
    }
    let file = if password.is_empty() {
        let file = setting("PASSWORD_FILE", "")?;
        if file.trim().is_empty() {
            missing.push("ROUTER_PASSWORD (or PASSWORD_FILE)");
        }
        Some(file)
    } else {
        None
    };
    ensure!(
        missing.is_empty(),
        "Missing or empty required environment variables: {}",
        missing.join(", ")
    );
    if let Some(file) = file {
        password = fs::read_to_string(file)
            .context("Cannot read the file specified by PASSWORD_FILE")?
            .trim_end_matches(['\r', '\n'])
            .to_string();
        ensure!(
            !password.is_empty(),
            "PASSWORD_FILE contains an empty password"
        );
    }
    Ok(Config {
        wan,
        zone: zone
            .parse()
            .context("TIME_ZONE must be a valid time zone, e.g. Europe/Amsterdam")?,
        poll_seconds: seconds("POLL_SECONDS", "10", 2)? as i64,
        flush_seconds: seconds("FLUSH_SECONDS", "300", 1)?,
        path: setting("DB_PATH", "stats.sqlite")?,
        listen: setting("LISTEN", "127.0.0.1:8080")?,
        router: RouterConfig {
            url,
            user,
            password,
            pin: setting("CERT_SHA256", "")?,
            ca: setting("CA_FILE", "")?,
        },
    })
}
