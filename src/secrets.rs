//! Production secret hygiene, enforced before the framework boots.
//!
//! In production (and staging, and any non-local environment) the process
//! refuses to start when a required secret is missing, still a placeholder
//! from `.env.example`, or too weak. Error messages name the variable only —
//! secret values are never printed or logged. Local/testing environments are
//! exempt so development and the offline test suite keep working; the
//! deployment templates (Compose/Helm) always set `APP_ENV=production`.

use std::collections::HashMap;

/// Minimum length for the single admin / changed password.
pub const PASSWORD_MIN: usize = 12;
/// bcrypt only uses the first 72 bytes; the framework rejects longer.
pub const PASSWORD_MAX_BYTES: usize = 72;
/// Minimum length for database role passwords in production.
pub const DB_PASSWORD_MIN: usize = 16;
/// Minimum length for APP_KEY material (generated keys are longer).
pub const APP_KEY_MIN: usize = 32;

const PLACEHOLDER_MARKERS: [&str; 6] = [
    "change_me",
    "changeme",
    "placeholder",
    "example",
    "replace_me",
    "your-",
];

const WEAK_PASSWORDS: [&str; 10] = [
    "password",
    "password123",
    "letmein",
    "admin",
    "secret",
    "task_tracker",
    "task-tracker",
    "postgres",
    "changeme",
    "change_me",
];

fn is_placeholder(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    PLACEHOLDER_MARKERS.iter().any(|m| lower.contains(m))
}

/// Password policy for admin creation and password change.
pub fn validate_password_policy(password: &str) -> Result<(), &'static str> {
    if password.chars().count() < PASSWORD_MIN {
        return Err("password must be at least 12 characters");
    }
    if password.len() > PASSWORD_MAX_BYTES {
        return Err("password must be at most 72 bytes");
    }
    if is_placeholder(password) || WEAK_PASSWORDS.contains(&password.to_ascii_lowercase().as_str())
    {
        return Err("password is a placeholder or too weak");
    }
    Ok(())
}

/// Extract the password component of a `scheme://user:pass@host/db` URL.
/// Returns `None` when there is no userinfo password (e.g. socket/peer auth).
fn database_url_password(url: &str) -> Option<String> {
    let after_scheme = url.split_once("://")?.1;
    let authority = after_scheme.split(['/', '?']).next()?;
    let userinfo = authority.rsplit_once('@')?.0;
    let password = userinfo.split_once(':')?.1;
    Some(password.to_string())
}

fn is_local_env(env: &str) -> bool {
    matches!(
        env.trim().to_ascii_lowercase().as_str(),
        "local" | "testing" | "development" | "test"
    )
}

/// Validate production secrets from a variable map. Returns one message per
/// problem (variable names only, never values); empty means OK to boot.
pub fn validate_production_secrets(vars: &HashMap<String, String>) -> Vec<String> {
    let env = vars
        .get("APP_ENV")
        .map(String::as_str)
        .unwrap_or("production");
    if is_local_env(env) {
        return Vec::new();
    }
    let mut problems = Vec::new();
    let get = |key: &str| vars.get(key).map(|v| v.trim()).filter(|v| !v.is_empty());

    if matches!(
        get("APP_DEBUG").map(str::to_ascii_lowercase).as_deref(),
        Some("true" | "1" | "on" | "yes")
    ) {
        problems.push("APP_DEBUG must be false in production".to_string());
    }

    match get("APP_KEY") {
        None => problems.push("APP_KEY is required in production".to_string()),
        Some(key) if is_placeholder(key) || key.chars().count() < APP_KEY_MIN => problems.push(
            "APP_KEY is a placeholder or too short; generate one with `key:generate --show`"
                .to_string(),
        ),
        _ => {}
    }

    match get("DATABASE_URL") {
        None => problems.push("DATABASE_URL is required in production".to_string()),
        Some(url) => {
            // Look at the password, not the whole URL: a real host may well be
            // called db.example.com.
            let password = database_url_password(url);
            if url.to_ascii_lowercase().contains("change_me")
                || password.as_deref().is_some_and(is_placeholder)
            {
                problems.push("DATABASE_URL still contains a placeholder".to_string());
            } else if let Some(password) = password
                && (password.chars().count() < DB_PASSWORD_MIN
                    || WEAK_PASSWORDS.contains(&password.to_ascii_lowercase().as_str()))
            {
                problems.push(format!(
                        "database password in DATABASE_URL must be at least {DB_PASSWORD_MIN} characters and not a known-weak value"
                    ));
            }
        }
    }

    // ADMIN_PASSWORD is only present in the one-off seed context; when it is
    // present it must satisfy the same policy as a changed password.
    if let Some(admin_password) = get("ADMIN_PASSWORD")
        && validate_password_policy(admin_password).is_err()
    {
        problems.push(
            "ADMIN_PASSWORD is a placeholder or does not meet the password policy \
                 (at least 12 characters)"
                .to_string(),
        );
    }

    problems
}

/// Commands that must run before secrets exist (key generation, help).
fn command_is_exempt(args: &[String]) -> bool {
    args.iter().skip(1).any(|arg| {
        matches!(
            arg.as_str(),
            "key:generate" | "--help" | "-h" | "help" | "--version" | "-V"
        )
    })
}

/// Boot gate called from `main` before the framework starts. Reads the same
/// sources the framework does (process env over `.env` in the working
/// directory) via the framework `Env`, so `.env`-only deployments are
/// checked too.
pub fn enforce_production_secrets() -> Result<(), Vec<String>> {
    let args: Vec<String> = std::env::args().collect();
    if command_is_exempt(&args) {
        return Ok(());
    }
    let env = laravel::config::Env::from_process();
    let mut vars = HashMap::new();
    for key in [
        "APP_ENV",
        "APP_DEBUG",
        "APP_KEY",
        "DATABASE_URL",
        "ADMIN_PASSWORD",
    ] {
        if let Some(value) = env.get::<String>(key) {
            vars.insert(key.to_string(), value);
        }
    }
    let problems = validate_production_secrets(&vars);
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn good() -> HashMap<String, String> {
        vars(&[
            ("APP_ENV", "production"),
            ("APP_DEBUG", "false"),
            (
                "APP_KEY",
                "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            ),
            (
                "DATABASE_URL",
                "postgres://task_tracker_app:a-long-random-db-password@db:5432/task_tracker",
            ),
        ])
    }

    #[test]
    fn good_production_secrets_pass() {
        assert!(validate_production_secrets(&good()).is_empty());
    }

    #[test]
    fn placeholder_secrets_fail_fast() {
        let mut v = good();
        v.insert("APP_KEY".into(), "CHANGE_ME".into());
        let problems = validate_production_secrets(&v);
        assert!(
            problems.iter().any(|p| p.contains("APP_KEY")),
            "{problems:?}"
        );
        assert!(!problems.join(" ").contains("CHANGE_ME"));

        let mut v = good();
        v.insert(
            "DATABASE_URL".into(),
            "postgres://task_tracker_app:CHANGE_ME@db:5432/task_tracker".into(),
        );
        assert!(
            validate_production_secrets(&v)
                .iter()
                .any(|p| p.contains("DATABASE_URL"))
        );

        let mut v = good();
        v.insert("ADMIN_PASSWORD".into(), "CHANGE_ME".into());
        assert!(
            validate_production_secrets(&v)
                .iter()
                .any(|p| p.contains("ADMIN_PASSWORD"))
        );
    }

    #[test]
    fn only_the_password_is_checked_for_placeholders() {
        let mut v = good();
        v.insert(
            "DATABASE_URL".into(),
            "postgres://task_tracker_app:a-long-random-db-password@db.example.com:5432/t".into(),
        );
        assert!(validate_production_secrets(&v).is_empty());
        v.insert(
            "DATABASE_URL".into(),
            "postgres://task_tracker_app:example-example-example@db:5432/t".into(),
        );
        assert!(!validate_production_secrets(&v).is_empty());
    }

    #[test]
    fn missing_and_weak_secrets_fail() {
        let v = vars(&[("APP_ENV", "production")]);
        let problems = validate_production_secrets(&v);
        assert_eq!(problems.len(), 2, "{problems:?}"); // APP_KEY + DATABASE_URL

        let mut v = good();
        v.insert(
            "DATABASE_URL".into(),
            "postgres://task_tracker_app:short@db:5432/task_tracker".into(),
        );
        assert!(!validate_production_secrets(&v).is_empty());

        let mut v = good();
        v.insert("APP_DEBUG".into(), "true".into());
        assert!(
            validate_production_secrets(&v)
                .iter()
                .any(|p| p.contains("APP_DEBUG"))
        );
    }

    #[test]
    fn local_and_testing_are_exempt() {
        for env in ["local", "testing"] {
            let v = vars(&[("APP_ENV", env), ("APP_KEY", "CHANGE_ME")]);
            assert!(validate_production_secrets(&v).is_empty(), "{env}");
        }
    }

    #[test]
    fn password_policy() {
        assert!(validate_password_policy("correct horse battery").is_ok());
        assert!(validate_password_policy("short").is_err());
        assert!(validate_password_policy("CHANGE_ME-please-now").is_err());
        assert!(validate_password_policy(&"a".repeat(73)).is_err());
    }
}
