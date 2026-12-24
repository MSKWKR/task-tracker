use laravel::foundation::ApplicationBuilder;
use laravel::inertia;
use laravel::prelude::*;

use crate::config::Tracker;
use crate::http::middleware::{HandleInertiaRequests, add_security_headers};
use crate::models::User;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            auth.session::<laravel::model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing.web(routes::web::routes).health("/up");
        })
        .with_middleware(|middleware, config| {
            // Without this the framework discards X-Forwarded-* and sees every
            // client behind a proxy as the proxy's own address, which would
            // make the login rate limit one shared bucket.
            let proxies = &config.section::<Tracker>().trusted_proxies.0;
            if !proxies.is_empty() {
                middleware.trust_proxies(proxies);
            }
            middleware.append(add_security_headers);
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .with_errors(|errors, _| {
            // Expired CSRF token on an Inertia visit: redirect back with a
            // flash notice instead of the bare 403 page.
            errors.render(|_: &laravel::http::middleware::TokenMismatch, request, _| {
                if request.header("X-Inertia").is_some() {
                    return Some(
                        Redirect::back()
                            .status(303)
                            .with("status", "The page expired. Please try again."),
                    );
                }
                None
            });
        })
}
