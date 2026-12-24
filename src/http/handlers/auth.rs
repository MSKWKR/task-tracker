use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, Inertia, Page, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::ValidRequest;

use crate::http::handlers::tasks;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
#[serde(deny_unknown_fields)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

#[laravel::auth::page(login)]
pub async fn show_login() -> Page {
    inertia::render("auth/Login", props! {})
}

pub async fn login(auth: Auth<User>, login: ValidRequest<Login>) -> laravel::Result<Redirect> {
    // Count only failures, keyed by email + IP; clear on success.
    let limit = Limit::per_minute(5);
    let key = format!(
        "login:{}|{}",
        login.email.to_lowercase(),
        login.request().ip()
    );
    rate_limit::check(&key, limit).await??;

    if let Err(error) = auth
        .attempt(&login.email, &login.password)
        .remember(login.remember)
        .await
    {
        rate_limit::hit(&key, limit).await?;
        return Err(error);
    }

    rate_limit::clear(&key).await?;
    Ok(Redirect::intended(tasks::board, ()))
}

pub async fn logout(auth: Auth<User>, inertia: Inertia) -> laravel::Result<Redirect> {
    auth.logout().await?;
    inertia.clear_history();
    Ok(Redirect::to("/login"))
}

#[laravel::input]
#[validate(authenticated)]
#[serde(deny_unknown_fields)]
pub struct ChangePassword {
    #[validate(required)]
    current_password: Password,
    #[validate(required, min_length(12))]
    new_password: Password,
    #[validate(required)]
    new_password_confirmation: Password,
}

pub async fn show_change_password() -> Page {
    inertia::render("auth/ChangePassword", props! {})
}

/// Change the logged-in user's password. Requires the current password,
/// is rate-limited like login (failures counted per user + IP), and the
/// framework `update_password` rotates the current session ID and
/// invalidates the user's other sessions/remember cookies. There is no
/// email reset path by design (no mail surface).
pub async fn change_password(
    auth: Auth<User>,
    input: ValidRequest<ChangePassword>,
) -> laravel::Result<Redirect> {
    let Some(user) = auth.user().await? else {
        laravel::abort!(401);
    };
    let limit = Limit::per_minute(5);
    let key = format!("change-password:{}|{}", user.id, input.request().ip());
    rate_limit::check(&key, limit).await??;

    if !auth.check_password(&input.current_password).await? {
        rate_limit::hit(&key, limit).await?;
        return Err(laravel::validation::InvalidInput::new()
            .with("current_password", "The current password is incorrect.")
            .into());
    }
    if input.new_password.as_str() != input.new_password_confirmation.as_str() {
        return Err(laravel::validation::InvalidInput::new()
            .with(
                "new_password_confirmation",
                "The new password confirmation does not match.",
            )
            .into());
    }
    if let Err(message) = crate::secrets::validate_password_policy(input.new_password.as_str()) {
        return Err(laravel::validation::InvalidInput::new()
            .with("new_password", message)
            .into());
    }
    if input.new_password.as_str() == input.current_password.as_str() {
        return Err(laravel::validation::InvalidInput::new()
            .with(
                "new_password",
                "The new password must differ from the current password.",
            )
            .into());
    }

    auth.update_password(&input.new_password).await?;
    rate_limit::clear(&key).await?;
    Ok(Redirect::to("/").with("status", "Password changed."))
}
