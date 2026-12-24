pub mod app;
pub mod config;
mod console;
pub mod domain;
pub mod http;
pub mod models;
pub mod routes;
pub mod secrets;
pub mod testing;

#[path = "../database/seeders/mod.rs"]
pub mod seeders;

pub use app::configure;
