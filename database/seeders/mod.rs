use laravel::db::seeder;
use laravel::model::create;
use laravel::prelude::*;

use crate::models::{Task, TaskStatus, User};

/// Idempotent production seeder:
/// - creates the admin user from ADMIN_EMAIL / ADMIN_PASSWORD if set and absent;
/// - seeds clearly-labeled example tasks once (matched by title) when
///   SEED_EXAMPLES=true.
#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    let email = std::env::var("ADMIN_EMAIL").unwrap_or_default();
    let password = std::env::var("ADMIN_PASSWORD").unwrap_or_default();
    if email.is_empty() || password.is_empty() {
        return Ok(());
    }
    if crate::secrets::validate_password_policy(&password).is_err() {
        // Never log the value; fail the seed so a placeholder/weak admin
        // password cannot slip in through the seed path.
        return Err(laravel::abort_with(
            500,
            "ADMIN_PASSWORD does not meet the password policy (at least 12 characters, not a placeholder)",
        ));
    }
    let email = email.to_lowercase();
    let user = match User::first_where(User::email.eq(&email)).await? {
        Some(user) => user,
        None => {
            create!(User {
                name: "Admin",
                email,
                password,
            })
            .await?
        }
    };

    if std::env::var("SEED_EXAMPLES").as_deref() != Ok("true") {
        return Ok(());
    }
    let examples: [(&str, i64, TaskStatus, &str); 5] = [
        (
            "Example: overdue task",
            -1,
            TaskStatus::Pending,
            "Seeded example — delete me.",
        ),
        (
            "Example: due today",
            0,
            TaskStatus::Working,
            "Seeded example — delete me.",
        ),
        (
            "Example: due in two days",
            2,
            TaskStatus::Pending,
            "Seeded example — delete me.",
        ),
        (
            "Example: due next week",
            7,
            TaskStatus::Pending,
            "Seeded example — delete me.",
        ),
        (
            "Example: already done",
            3,
            TaskStatus::Done,
            "Seeded example — delete me.",
        ),
    ];
    for (title, offset_days, status, notes) in examples {
        let exists = Task::query()
            .filter(Task::user_id.eq(user.id))
            .filter(Task::title.eq(title))
            .exists()
            .await?;
        if exists {
            continue;
        }
        let deadline = crate::config::today().plus(offset_days.days());
        let done_at = if status == TaskStatus::Done {
            Some(laravel::now().timestamp())
        } else {
            None
        };
        create!(Task {
            user_id: user.id,
            title,
            deadline,
            notes,
            status,
            done_at,
        })
        .await?;
    }
    Ok(())
}
