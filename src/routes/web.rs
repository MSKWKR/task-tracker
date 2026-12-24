use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;

use crate::http::handlers::{auth, tasks};

pub fn routes(route: &mut Router) {
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", auth::show_login);
        route.post("/login", auth::login);
    });

    route.middleware(Authenticate).group(|route| {
        route.get("/", tasks::board);
        route.get("/next", tasks::next);
        route.get("/archive", tasks::archive);
        route.post("/tasks", tasks::store);
        route.put("/tasks/{id}", tasks::update_task);
        route.post("/tasks/{id}/move", tasks::move_task);
        route.post("/tasks/{id}/restore", tasks::restore);
        route.delete("/tasks/{id}", tasks::destroy);
        route.get("/password", auth::show_change_password);
        route.post("/password", auth::change_password);
        route.post("/logout", auth::logout);
    });

    route.fallback(async || laravel::abort(404));
}
