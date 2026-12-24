mod archive_tasks;
mod create_admin;
mod reset_password;

use laravel::console::Console;
use laravel::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("tasks:archive").daily();
}

/// Read a password that meets the policy from `ADMIN_PASSWORD`, or from a
/// masked prompt when the variable is unset.
async fn read_admin_password(console: &mut Console) -> laravel::Result<String> {
    let password = match std::env::var("ADMIN_PASSWORD") {
        Ok(password) if !password.is_empty() => password,
        _ => {
            console
                .password("New password (at least 12 characters)")
                .required(true)
                .await?
        }
    };
    if let Err(message) = crate::secrets::validate_password_policy(&password) {
        console.error(format!("Refusing that password: {message}."));
        return Err(laravel::abort_with(422, message));
    }
    Ok(password)
}
