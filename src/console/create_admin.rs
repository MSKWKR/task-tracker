use laravel::console::{Console, command};
use laravel::model::create;

use crate::models::User;

/// Create (or report) the single admin user. Registration is disabled;
/// this is the only account-creation path.
///
/// The password is never taken from argv (visible in shell history and
/// the process list): it comes from the `ADMIN_PASSWORD` environment
/// variable when set, otherwise from a masked interactive prompt.
#[command("app:create-admin")]
pub async fn create_admin(
    /// Admin email address.
    #[arg(long)]
    email: String,
    /// Admin display name.
    #[arg(long, default_value = "Admin")]
    name: String,
    console: &mut Console,
) -> laravel::Result<()> {
    if User::first_where(User::email.eq(email.to_lowercase()))
        .await?
        .is_some()
    {
        console.warn("A user with that email already exists; nothing changed.");
        return Ok(());
    }
    let password = super::read_admin_password(console).await?;
    create!(User {
        name,
        email: email.to_lowercase(),
        password,
    })
    .await?;
    console.success("Admin user created.");
    Ok(())
}
