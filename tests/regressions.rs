//! Offline regression suite. No test calls external services: requests are
//! dispatched in-process through the full middleware stack, and the only
//! database is the local/test Postgres from DATABASE_URL (refresh_database
//! isolates each test). Run with `cargo test --offline` after `cargo fetch`.

use app::models::{Task, TaskStatus, User};
use laravel::model::create;
use laravel::testing::prelude::*;

async fn make_user(email: &str) -> User {
    create!(User {
        name: "Test User",
        email,
        password: "correct horse battery staple",
    })
    .await
    .unwrap()
}

async fn make_task(user: &User, title: &str, deadline: &str) -> Task {
    create!(Task {
        user_id: user.id,
        title,
        deadline: deadline.parse::<laravel::time::civil::Date>().unwrap(),
        notes: "",
        status: TaskStatus::Pending,
    })
    .await
    .unwrap()
}

#[laravel::test]
async fn guests_are_redirected_to_login(app: Application) {
    app.get("/").await.assert_redirect_to("/login");
    app.get("/next").await.assert_redirect_to("/login");
    app.get("/archive").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn login_works_and_is_rate_limited(app: Application) {
    let _user = make_user("admin@example.com").await;
    for _ in 0..5 {
        app.post("/login")
            .from("/login")
            .form([
                ("email", "admin@example.com"),
                ("password", "wrong-password"),
            ])
            .await
            .assert_redirect_back_with_errors(&["email"]);
    }
    // Sixth failed attempt inside the window is throttled.
    app.post("/login")
        .from("/login")
        .form([
            ("email", "admin@example.com"),
            ("password", "wrong-password"),
        ])
        .await
        .assert_status(429);
}

#[laravel::test]
async fn owner_scoping_hides_other_users_tasks(app: Application) {
    let owner = make_user("owner@example.com").await;
    let intruder = make_user("intruder@example.com").await;
    let task = make_task(&owner, "private", "2026-12-20").await;

    // IDOR: every verb on another user's id is a generic 404.
    app.post(format!("/tasks/{}/move", task.id))
        .acting_as(&intruder)
        .form([("status", "done")])
        .await
        .assert_status(404);
    app.delete(format!("/tasks/{}", task.id))
        .acting_as(&intruder)
        .await
        .assert_status(404);
    app.post(format!("/tasks/{}/restore", task.id))
        .acting_as(&intruder)
        .await
        .assert_status(404);

    // The task is untouched.
    let fresh = Task::find(task.id).await.unwrap().unwrap();
    assert_eq!(fresh.status, TaskStatus::Pending);
}

#[laravel::test]
async fn validation_rejects_bad_status_date_and_lengths(app: Application) {
    let user = make_user("v@example.com").await;
    let task = make_task(&user, "ok", "2026-12-20").await;

    // Status enum allowlist.
    app.post(format!("/tasks/{}/move", task.id))
        .acting_as(&user)
        .from("/")
        .form([("status", "archived")])
        .await
        .assert_redirect_back_with_errors(&["status"]);

    // Strict calendar date.
    app.post("/tasks")
        .acting_as(&user)
        .from("/")
        .form([
            ("title", "bad date"),
            ("deadline", "2026-02-30"),
            ("notes", ""),
        ])
        .await
        .assert_redirect_back_with_errors(&["deadline"]);

    // Title / notes caps.
    let long_title = "a".repeat(121);
    app.post("/tasks")
        .acting_as(&user)
        .from("/")
        .form([
            ("title", long_title.as_str()),
            ("deadline", "2026-12-20"),
            ("notes", ""),
        ])
        .await
        .assert_redirect_back_with_errors(&["title"]);
    let long_notes = "n".repeat(2001);
    app.post("/tasks")
        .acting_as(&user)
        .from("/")
        .form([
            ("title", "ok"),
            ("deadline", "2026-12-20"),
            ("notes", long_notes.as_str()),
        ])
        .await
        .assert_redirect_back_with_errors(&["notes"]);
}

#[laravel::test]
async fn mass_assignment_fields_are_rejected(app: Application) {
    let user = make_user("m@example.com").await;
    let other = make_user("other@example.com").await;
    let response = app
        .post("/tasks")
        .acting_as(&user)
        .from("/")
        .form([
            ("title", "sneaky"),
            ("deadline", "2026-12-20"),
            ("notes", ""),
            ("user_id", &other.id.to_string()),
            ("archived_at", "2026-01-01T00:00:00Z"),
        ])
        .await;
    // Strict input structs reject unexpected fields outright.
    assert!(
        response.status().is_client_error() || response.status().is_redirection(),
        "unexpected fields must not create a task, got {}",
        response.status()
    );
    let count = Task::query().count().await.unwrap();
    assert_eq!(count, 0, "mass-assignment attempt must not persist");
}

#[laravel::test]
async fn xss_and_sqli_payloads_are_inert_data(app: Application) {
    let user = make_user("x@example.com").await;
    let payload = "<script>alert(1)</script>";
    let sqli = "'; DROP TABLE tasks; --";
    let task = create!(Task {
        user_id: user.id,
        title: payload,
        deadline: "2026-12-20".parse::<laravel::time::civil::Date>().unwrap(),
        notes: sqli,
        status: TaskStatus::Pending,
    })
    .await
    .unwrap();

    // Stored verbatim as data; table still exists; rendering is text-only
    // in Vue (interpolation, no v-html) so the payload cannot execute.
    let fresh = Task::find(task.id).await.unwrap().unwrap();
    assert_eq!(fresh.title, payload);
    assert_eq!(fresh.notes, sqli);
    app.get("/").acting_as(&user).await.assert_ok();
}

#[laravel::test]
async fn move_transitions_set_and_clear_done_at(app: Application) {
    let user = make_user("move@example.com").await;
    let task = make_task(&user, "move me", "2026-12-20").await;

    app.post(format!("/tasks/{}/move", task.id))
        .acting_as(&user)
        .form([("status", "done")])
        .await
        .assert_redirect();
    let done = Task::find(task.id).await.unwrap().unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    assert!(done.done_at.is_some());

    app.post(format!("/tasks/{}/move", task.id))
        .acting_as(&user)
        .form([("status", "working")])
        .await
        .assert_redirect();
    let working = Task::find(task.id).await.unwrap().unwrap();
    assert_eq!(working.status, TaskStatus::Working);
    assert!(working.done_at.is_none());
    assert!(working.archived_at.is_none());
}

#[laravel::test]
async fn done_tasks_auto_archive_after_seven_days_and_restore(app: Application) {
    let user = make_user("archive@example.com").await;
    let mut task = make_task(&user, "old done", "2026-12-01").await;
    let eight_days_ago = laravel::now().minus(8.days()).timestamp();
    laravel::model::update!(task {
        status: TaskStatus::Done,
        done_at: eight_days_ago,
    })
    .await
    .unwrap();

    // Board load sweeps elapsed done tasks into the archive.
    app.get("/").acting_as(&user).await.assert_ok();
    let archived = Task::find(task.id).await.unwrap().unwrap();
    assert!(archived.archived_at.is_some());

    app.post(format!("/tasks/{}/restore", task.id))
        .acting_as(&user)
        .await
        .assert_redirect();
    let restored = Task::find(task.id).await.unwrap().unwrap();
    assert!(restored.archived_at.is_none());
    assert_eq!(restored.status, TaskStatus::Done);
}

#[laravel::test]
async fn seed_is_idempotent(_app: Application) {
    // Seeder reads ADMIN_*/SEED_EXAMPLES from env; in tests those are unset,
    // so seeding is a no-op and safe to run repeatedly. The env-driven path
    // is exercised in deployment smoke tests (see knowledge/testing.md).
    app::seeders::database().await.unwrap();
    app::seeders::database().await.unwrap();
    assert_eq!(User::query().count().await.unwrap(), 0);
}

#[laravel::test]
async fn change_password_requires_current_and_rotates_credential(app: Application) {
    let user = make_user("pw@example.com").await;

    // Guests cannot reach the page.
    app.get("/password").await.assert_redirect_to("/login");

    // Wrong current password is rejected and changes nothing.
    app.post("/password")
        .acting_as(&user)
        .from("/password")
        .form([
            ("current_password", "not-the-password"),
            ("new_password", "a-brand-new-password"),
            ("new_password_confirmation", "a-brand-new-password"),
        ])
        .await
        .assert_redirect_back_with_errors(&["current_password"]);

    // Too-short new password is rejected by policy.
    app.post("/password")
        .acting_as(&user)
        .from("/password")
        .form([
            ("current_password", "correct horse battery staple"),
            ("new_password", "short"),
            ("new_password_confirmation", "short"),
        ])
        .await
        .assert_redirect_back_with_errors(&["new_password"]);

    // Correct change succeeds; old password stops working, new one works.
    app.post("/password")
        .acting_as(&user)
        .from("/password")
        .form([
            ("current_password", "correct horse battery staple"),
            ("new_password", "a-brand-new-password"),
            ("new_password_confirmation", "a-brand-new-password"),
        ])
        .await
        .assert_redirect();
    app.post("/logout").acting_as(&user).await.assert_redirect();
    app.post("/login")
        .from("/login")
        .form([
            ("email", "pw@example.com"),
            ("password", "correct horse battery staple"),
        ])
        .await
        .assert_redirect_back_with_errors(&["email"]);
    app.post("/login")
        .from("/login")
        .form([
            ("email", "pw@example.com"),
            ("password", "a-brand-new-password"),
        ])
        .await
        .assert_redirect();
}

#[laravel::test]
async fn change_password_is_rate_limited(app: Application) {
    let user = make_user("pwlimit@example.com").await;
    for _ in 0..5 {
        app.post("/password")
            .acting_as(&user)
            .from("/password")
            .form([
                ("current_password", "wrong-password"),
                ("new_password", "a-brand-new-password"),
                ("new_password_confirmation", "a-brand-new-password"),
            ])
            .await
            .assert_redirect_back_with_errors(&["current_password"]);
    }
    app.post("/password")
        .acting_as(&user)
        .from("/password")
        .form([
            ("current_password", "wrong-password"),
            ("new_password", "a-brand-new-password"),
            ("new_password_confirmation", "a-brand-new-password"),
        ])
        .await
        .assert_status(429);
}

#[laravel::test]
async fn security_headers_present_hsts_only_on_https(app: Application) {
    // Test APP_URL is http, so HSTS must NOT be emitted (it would pin
    // browsers to https for a plain-http deployment). The https branch is
    // unit-tested via hsts_enabled in security_headers.rs.
    let response = app.get("/login").await;
    response.assert_ok();
    response.assert_header_present("content-security-policy");
    response.assert_header_missing("strict-transport-security");
}

/// The task as it is in the database now.
async fn stored(id: i64) -> Task {
    Task::find(id).await.unwrap().unwrap()
}

#[laravel::test]
async fn tasks_can_be_created_and_edited_without_notes(app: Application) {
    // The framework turns "" into null, which used to be rejected as
    // "The notes field is required." - the form could not save a plain task.
    let user = make_user("notes@example.com").await;
    for (title, notes) in [
        ("empty", serde_json::json!("")),
        ("null", serde_json::Value::Null),
    ] {
        app.post("/tasks")
            .acting_as(&user)
            .from("/")
            .json(serde_json::json!({ "title": title, "deadline": "2026-12-20", "notes": notes }))
            .await
            .assert_redirect_back_without_errors();
    }
    app.post("/tasks")
        .acting_as(&user)
        .from("/")
        .json(serde_json::json!({ "title": "missing", "deadline": "2026-12-20" }))
        .await
        .assert_redirect_back_without_errors();
    let tasks = Task::query().get().await.unwrap();
    assert_eq!(tasks.len(), 3);
    assert!(tasks.iter().all(|task| task.notes.is_empty()));

    // Notes are kept as typed, and can be cleared again.
    let id = tasks[0].id;
    for notes in ["line one\nline two", ""] {
        app.put(format!("/tasks/{id}"))
            .acting_as(&user)
            .from("/")
            .json(
                serde_json::json!({ "title": "edited", "deadline": "2027-01-02", "notes": notes }),
            )
            .await
            .assert_redirect_back_without_errors();
        let task = stored(id).await;
        assert_eq!(
            (task.title.as_str(), task.notes.as_str()),
            ("edited", notes)
        );
        assert_eq!(task.deadline.to_string(), "2027-01-02");
    }
}

#[laravel::test]
async fn unstorable_text_is_a_field_error_not_a_server_error(app: Application) {
    let user = make_user("nul@example.com").await;
    for (field, title, notes) in [
        ("title", "a\u{0}b", ""),
        ("title", "two\nlines", ""),
        ("notes", "ok", "a\u{0}b"),
    ] {
        app.post("/tasks")
            .acting_as(&user)
            .from("/")
            .json(serde_json::json!({ "title": title, "deadline": "2026-12-20", "notes": notes }))
            .await
            .assert_status(422)
            .assert_invalid(&[field]);
    }
    assert_eq!(Task::query().count().await.unwrap(), 0);
}

#[laravel::test]
async fn deadlines_must_be_plain_calendar_dates(app: Application) {
    let user = make_user("dates@example.com").await;
    for deadline in [
        "2026-02-29",
        "2026-13-01",
        "2026-2-03",
        "2026/02/03",
        "20260203",
        "2026-12-15T00:00:00Z",
        "-005000-01-01",
        "'; DROP TABLE tasks; --",
        "",
    ] {
        app.post("/tasks")
            .acting_as(&user)
            .from("/")
            .json(serde_json::json!({ "title": "x", "deadline": deadline }))
            .await
            .assert_status(422)
            .assert_invalid(&["deadline"]);
    }
    app.post("/tasks")
        .acting_as(&user)
        .from("/")
        .json(serde_json::json!({ "title": "leap day", "deadline": "2028-02-29" }))
        .await
        .assert_redirect_back_without_errors();
}

#[laravel::test]
async fn length_caps_count_characters_end_to_end(app: Application) {
    let user = make_user("cjk@example.com").await;
    app.post("/tasks")
        .acting_as(&user)
        .from("/")
        .json(serde_json::json!({
            "title": "任".repeat(120), "deadline": "2026-12-20", "notes": "😀".repeat(2000),
        }))
        .await
        .assert_redirect_back_without_errors();
    let task = Task::query().first().await.unwrap().unwrap();
    assert_eq!(task.title.chars().count(), 120);
    assert_eq!(task.notes.chars().count(), 2000);
}

#[laravel::test]
async fn task_cap_is_reported_on_the_form(app: Application) {
    let user = make_user("cap@example.com").await;
    let owner = user.id;
    laravel::db::query!(
        "insert into tasks (user_id, title, deadline, notes, status, created_at, updated_at) \
         select {owner}, 'bulk', '2026-12-20', '', 'pending', now(), now() \
         from generate_series(1, 1000)"
    )
    .insert()
    .await
    .unwrap();
    app.post("/tasks")
        .acting_as(&user)
        .from("/")
        .json(serde_json::json!({ "title": "one too many", "deadline": "2026-12-20" }))
        .await
        .assert_status(422)
        .assert_invalid(&["title"]);
    assert_eq!(Task::query().count().await.unwrap(), 1000);
}

#[laravel::test]
async fn another_users_task_cannot_be_updated(app: Application) {
    let owner = make_user("owner2@example.com").await;
    let intruder = make_user("intruder2@example.com").await;
    let task = make_task(&owner, "private", "2026-12-20").await;
    for id in [task.id, task.id + 1000] {
        app.put(format!("/tasks/{id}"))
            .acting_as(&intruder)
            .json(serde_json::json!({ "title": "stolen", "deadline": "2026-12-20" }))
            .await
            .assert_status(404);
    }
    assert_eq!(stored(task.id).await.title, "private");
    // Nor does it show up on any page.
    for page in ["/", "/next", "/archive"] {
        app.get(page)
            .acting_as(&intruder)
            .await
            .assert_ok()
            .assert_dont_see("private");
    }
}

#[laravel::test]
async fn guests_cannot_change_anything_and_cannot_register(app: Application) {
    let owner = make_user("owner3@example.com").await;
    let task = make_task(&owner, "safe", "2026-12-20").await;
    app.post("/tasks").await.assert_redirect_to("/login");
    app.put(format!("/tasks/{}", task.id))
        .await
        .assert_redirect_to("/login");
    app.post(format!("/tasks/{}/move", task.id))
        .await
        .assert_redirect_to("/login");
    app.delete(format!("/tasks/{}", task.id))
        .await
        .assert_redirect_to("/login");
    app.get("/register").await.assert_status(404);
    app.post("/register").await.assert_status(404);
    assert_eq!(stored(task.id).await.title, "safe");
}

#[laravel::test]
async fn moving_a_done_task_to_done_keeps_its_archive_countdown(app: Application) {
    let user = make_user("samecol@example.com").await;
    let mut task = make_task(&user, "finished", "2026-12-01").await;
    let finished = laravel::now().minus(6.days()).timestamp();
    laravel::model::update!(task {
        status: TaskStatus::Done,
        done_at: finished
    })
    .await
    .unwrap();
    let before = stored(task.id).await.done_at;
    app.post(format!("/tasks/{}/move", task.id))
        .acting_as(&user)
        .form([("status", "done")])
        .await
        .assert_redirect();
    assert_eq!(stored(task.id).await.done_at, before);
}

#[laravel::test]
async fn restoring_a_task_that_is_not_archived_changes_nothing(app: Application) {
    let user = make_user("stale@example.com").await;
    let task = make_task(&user, "still open", "2026-12-20").await;
    app.post(format!("/tasks/{}/restore", task.id))
        .acting_as(&user)
        .await
        .assert_redirect();
    assert_eq!(stored(task.id).await.status, TaskStatus::Pending);
}

#[laravel::test]
async fn archive_command_archives_only_elapsed_done_tasks(app: Application) {
    let first = make_user("one@example.com").await;
    let second = make_user("two@example.com").await;
    let mut ids = Vec::new();
    for (user, title, status, days_ago) in [
        (&first, "due", TaskStatus::Done, 7),
        (&second, "due, other user", TaskStatus::Done, 30),
        (&first, "too recent", TaskStatus::Done, 6),
        (&first, "not done", TaskStatus::Working, 30),
    ] {
        let mut task = make_task(user, title, "2026-12-01").await;
        laravel::model::update!(task {
            status,
            done_at: laravel::now().minus(days_ago.days()).timestamp(),
        })
        .await
        .unwrap();
        ids.push(task.id);
    }
    app.command("tasks:archive")
        .await
        .assert_successful()
        .assert_error_output_contains("Archived 2 task(s).");
    app.command("tasks:archive")
        .await
        .assert_error_output_contains("Archived 0 task(s).");
    let mut archived = Vec::new();
    for id in ids {
        archived.push(stored(id).await.archived_at.is_some());
    }
    assert_eq!(archived, [true, true, false, false]);
}

#[laravel::test]
async fn next_view_orders_by_deadline_then_id_and_leaves_out_done(app: Application) {
    let user = make_user("next@example.com").await;
    make_task(&user, "later", "2999-01-01").await;
    make_task(&user, "tie-first", "2020-01-02").await;
    make_task(&user, "tie-second", "2020-01-02").await;
    make_task(&user, "oldest", "2020-01-01").await;
    let mut done = make_task(&user, "finished-one", "2020-01-01").await;
    laravel::model::update!(done {
        status: TaskStatus::Done,
        done_at: laravel::now().timestamp()
    })
    .await
    .unwrap();
    app.get("/next")
        .acting_as(&user)
        .await
        .assert_see_in_order(&["oldest", "tie-first", "tie-second", "later"])
        .assert_dont_see("finished-one");
}

#[laravel::test(app = app::testing::create_behind_proxy_in_taipei)]
async fn overdue_follows_the_configured_time_zone(app: Application) {
    let user = make_user("tz@example.com").await;
    make_task(&user, "due on the 15th", "2026-12-15").await;
    // 23:59 on the 15th in Taipei, then one minute later. Still the 15th in UTC.
    for (time, today, overdue) in [
        ("2026-12-15T15:59:00Z", "2026-12-15", false),
        ("2026-12-15T16:00:00Z", "2026-12-16", true),
    ] {
        app.travel_to(time.parse::<laravel::time::Timestamp>().unwrap());
        let page = app.get("/").acting_as(&user).await;
        page.assert_inertia()
            .equals("today", today)
            .equals("tasks.0.overdue", overdue);
    }
}

#[laravel::test(app = app::testing::create_behind_proxy_in_taipei)]
async fn forwarded_headers_count_only_from_the_trusted_proxy(app: Application) {
    // From the proxy: https is believed.
    app.get("/login")
        .with_ip([10, 0, 0, 1])
        .header("x-forwarded-proto", "https")
        .await
        .assert_ok()
        .assert_header_present("strict-transport-security");
    // From anyone else: ignored.
    app.get("/login")
        .with_ip([10, 0, 0, 2])
        .header("x-forwarded-proto", "https")
        .await
        .assert_ok()
        .assert_header_missing("strict-transport-security");
}

#[laravel::test(app = app::testing::create_behind_proxy_in_taipei)]
async fn login_limit_is_per_client_behind_a_proxy(app: Application) {
    make_user("shared@example.com").await;
    let attempt = |peer: [u8; 4], client: &'static str, password: &'static str| {
        app.post("/login")
            .from("/login")
            .with_ip(peer)
            .header("x-forwarded-for", client)
            .form([("email", "shared@example.com"), ("password", password)])
    };
    for _ in 0..5 {
        attempt([10, 0, 0, 1], "203.0.113.7", "wrong").await;
    }
    attempt([10, 0, 0, 1], "203.0.113.7", "wrong")
        .await
        .assert_status(429);
    // An attacker must not be able to lock the owner out from elsewhere.
    attempt(
        [10, 0, 0, 1],
        "198.51.100.9",
        "correct horse battery staple",
    )
    .await
    .assert_redirect_to("/");

    // A client that is not the proxy cannot dodge the limit by lying.
    for client in ["1.1.1.1", "2.2.2.2", "3.3.3.3", "4.4.4.4", "5.5.5.5"] {
        attempt([192, 0, 2, 1], client, "wrong").await;
    }
    attempt([192, 0, 2, 1], "6.6.6.6", "wrong")
        .await
        .assert_status(429);
}

#[test]
fn invalid_proxy_or_time_zone_stops_the_boot() {
    for (name, value) in [("TRUSTED_PROXIES", "1"), ("APP_TIMEZONE", "Mars/Olympus")] {
        let boot = std::panic::catch_unwind(|| {
            app::testing::configure().with_env(name, value).create();
        });
        let message = *boot.expect_err(name).downcast::<String>().unwrap();
        assert!(message.contains(name), "{message}");
    }
}

#[laravel::test]
async fn cross_site_posts_are_refused(app: Application) {
    let user = make_user("csrf@example.com").await;
    let task = make_task(&user, "keep", "2026-12-20").await;
    app.post(format!("/tasks/{}/move", task.id))
        .acting_as(&user)
        .header("sec-fetch-site", "cross-site")
        .form([("status", "done")])
        .await
        .assert_status(403);
    assert_eq!(stored(task.id).await.status, TaskStatus::Pending);
}

#[laravel::test(app = app::testing::create_behind_proxy_in_taipei)]
async fn logout_and_password_reset_end_sessions(app: Application) {
    make_user("sessions@example.com").await;
    let login = |password: &'static str| {
        app.post("/login")
            .from("/login")
            .form([("email", "sessions@example.com"), ("password", password)])
    };

    // The old cookie is dead after logout, not just cleared in the browser.
    let session = login("correct horse battery staple").await;
    app.get("/").with_cookies_from(&session).await.assert_ok();
    app.post("/logout")
        .with_cookies_from(&session)
        .await
        .assert_redirect_to("/login");
    app.get("/")
        .with_cookies_from(&session)
        .await
        .assert_redirect_to("/login");

    // An operator reset signs out every session and replaces the password.
    let session = login("correct horse battery staple").await;
    app.get("/").with_cookies_from(&session).await.assert_ok();
    app.command("app:reset-password --email Sessions@example.com")
        .expects_password(
            "New password (at least 12 characters)",
            "a-replacement-password",
        )
        .await
        .assert_successful()
        .assert_output_missing("a-replacement-password")
        .assert_error_output_missing("a-replacement-password");
    app.get("/")
        .with_cookies_from(&session)
        .await
        .assert_redirect_to("/login");
    login("correct horse battery staple")
        .await
        .assert_redirect_back_with_errors(&["email"]);
    login("a-replacement-password")
        .await
        .assert_redirect_to("/");
}

#[laravel::test]
async fn password_reset_refuses_unknown_users_and_weak_passwords(app: Application) {
    let user = make_user("weak@example.com").await;
    app.command("app:reset-password --email nobody@example.com")
        .await
        .assert_failed();
    app.command("app:reset-password --email weak@example.com")
        .expects_password("New password (at least 12 characters)", "short")
        .await
        .assert_failed();
    let fresh = User::find(user.id).await.unwrap().unwrap();
    assert_eq!(
        format!("{:?}", fresh.password),
        format!("{:?}", user.password)
    );
}
