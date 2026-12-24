use std::process::ExitCode;

fn main() -> ExitCode {
    // Fail fast on placeholder/weak production secrets before booting.
    // Messages name variables only; values are never printed.
    if let Err(problems) = app::secrets::enforce_production_secrets() {
        for problem in &problems {
            eprintln!("refusing to start: {problem}");
        }
        return ExitCode::FAILURE;
    }
    app::configure().run()
}
