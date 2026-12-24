use laravel::foundation::{Application, ApplicationBuilder};

pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .refresh_database()
}

pub fn create() -> Application {
    configure().create()
}

/// The app as deployed for a user in Taipei behind a proxy at 10.0.0.1, with
/// sessions stored in the database as they are in production.
pub fn create_behind_proxy_in_taipei() -> Application {
    configure()
        .with_envs([
            ("TRUSTED_PROXIES", "10.0.0.1"),
            ("APP_TIMEZONE", "Asia/Taipei"),
            ("SESSION_DRIVER", "database"),
        ])
        .create()
}
