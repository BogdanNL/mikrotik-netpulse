use std::process::Command;

fn startup_error(overrides: &[(&str, &str)]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_mikrotik-stats"))
        .env_clear()
        // Fail before polling even if the configuration passes validation.
        .env("DB_PATH", ":memory:")
        .env("LISTEN", "invalid")
        .envs(overrides.iter().copied())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let log = String::from_utf8(output.stderr).unwrap();
    assert!(!log.contains("secret-value"));
    log
}

#[test]
fn lists_all_missing_variables_together() {
    let log = startup_error(&[("WAN", "  "), ("ROUTER_USER", "")]);
    for name in [
        "ROUTER_URL",
        "ROUTER_USER",
        "WAN",
        "TIME_ZONE",
        "ROUTER_PASSWORD",
        "PASSWORD_FILE",
    ] {
        assert!(log.contains(name), "{log}");
    }
}

fn configured(extra: &[(&str, &str)]) -> String {
    let mut vars = vec![
        ("WAN", "wan"),
        ("TIME_ZONE", "UTC"),
        ("ROUTER_URL", "https://127.0.0.1"),
        ("ROUTER_USER", "reader"),
    ];
    vars.extend_from_slice(extra);
    startup_error(&vars)
}

#[test]
fn explains_password_alternatives_and_file_errors() {
    let log = configured(&[("ROUTER_PASSWORD", "")]);
    assert!(log.contains("ROUTER_PASSWORD (or PASSWORD_FILE)"), "{log}");
    let log = configured(&[("PASSWORD_FILE", "/dev/null")]);
    assert!(
        log.contains("PASSWORD_FILE contains an empty password"),
        "{log}"
    );
    let log = configured(&[("PASSWORD_FILE", "/dev/null/secret-value")]);
    assert!(
        log.contains("Cannot read the file specified by PASSWORD_FILE"),
        "{log}"
    );
    let log = configured(&[
        ("PASSWORD_FILE", "/dev/null"),
        ("ROUTER_PASSWORD", "secret-value"),
    ]);
    assert!(log.contains("LISTEN"), "{log}");
}

#[test]
fn identifies_invalid_settings_without_printing_values() {
    for name in [
        "ROUTER_URL",
        "TIME_ZONE",
        "POLL_SECONDS",
        "FLUSH_SECONDS",
        "CERT_SHA256",
    ] {
        let log = configured(&[("ROUTER_PASSWORD", "secret-value"), (name, "secret-value")]);
        assert!(log.contains(name), "{log}");
    }
}
