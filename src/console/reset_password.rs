use laravel::console::{Console, command};
use laravel::db::{self, col};
use laravel::model::update;

use crate::models::User;

/// Set a new password for an existing user who is locked out.
///
/// The app sends no email, so this is the recovery path. It also signs the
/// user out everywhere, since a reset may follow a suspected compromise. The
/// password comes from `ADMIN_PASSWORD` or a masked prompt, never from argv.
#[command("app:reset-password")]
pub async fn reset_password(
    /// Email address of the user to reset.
    #[arg(long)]
    email: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let Some(mut user) = User::first_where(User::email.eq(email.trim().to_lowercase())).await?
    else {
        console.error("No user has that email; nothing changed.");
        return Err(laravel::abort_with(404, "no user has that email"));
    };
    let password = super::read_admin_password(console).await?;
    update!(user {
        password,
        remember_token: None::<laravel::auth::RememberToken>,
    })
    .await?;
    db::table("sessions")
        .filter(col("user_id").eq(user.id))
        .delete()
        .await?;
    console.success("Password changed and every session signed out.");
    Ok(())
}
