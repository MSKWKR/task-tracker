use laravel::inertia::{self, Props, props};
use laravel::prelude::*;

use crate::models::User;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;
        let status = request
            .session()
            .ok()
            .and_then(|s| s.get::<String>("status"));
        Ok(props! {
            name => laravel::config().app.name.clone(),
            auth => serde_json::json!({ "user": user }),
            status => status,
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }

    fn configure(&self, config: inertia::Config) -> inertia::Config {
        config.encrypt_history(true)
    }
}
