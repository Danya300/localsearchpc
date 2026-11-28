mod services;

use nsh_core::prelude::*;
use std::path::PathBuf;

/// The backend of LocalSearchPC: every call goes through `LocalSearchPC.request`.
#[module]
pub struct LocalSearchPC;

#[module]
impl LocalSearchPC {
    /// Runs a backend route with a JSON payload and returns its JSON result.
    pub async fn request(route: String, body: String) -> Result<String, String> {
        let result = blocking(move || services::dispatch(&route, &body))
            .await
            .map_err(|err| err.to_string())?;
        result
    }
}

#[native_module("localsearchpc-native")]
fn native(registry: &mut Registry) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        services::log_line(&format!("PANIC {info}"));
        previous(info);
    }));
    services::log_line("native module loaded");
    if std::env::args().any(|arg| arg == "--self-test") {
        let out = std::env::args()
            .find_map(|arg| arg.strip_prefix("--self-test-out=").map(PathBuf::from))
            .unwrap_or_else(|| std::env::temp_dir().join("localsearchpc-selftest.json"));
        let code = services::selftest::run(&out);
        std::process::exit(code);
    }
    registry.module::<LocalSearchPC>();
}
