//! The second start: it hands its files (or only "come to the front") to the instance that owns the bus name and ends. The
//! launching program's activation token and startup id go along, so the running window may take the focus.

use super::service::{ACTIVATION_TOKEN, DESKTOP_STARTUP_ID};
use crate::system::activation::StartupTokens;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;
use zbus::zvariant::Value;

/// How long the running instance may take to accept the request.
const TIMEOUT: Duration = Duration::from_secs(5);
const INTERFACE: &str = "org.freedesktop.Application";

/// Calls `Open` (with `paths`) or `Activate` (without) on `bus_name`; returns when the running instance has taken the request.
pub fn forward(bus_name: &str, object_path: &str, paths: &[PathBuf], tokens: &StartupTokens) -> Result<(), String> {
    let connection = zbus::blocking::connection::Builder::session()
        .and_then(|b| b.method_timeout(TIMEOUT).build())
        .map_err(|e| format!("no session bus: {e}"))?;
    let mut platform_data: HashMap<&str, Value<'_>> = HashMap::new();
    if let Some(token) = tokens.activation_token.as_deref() {
        platform_data.insert(ACTIVATION_TOKEN, Value::from(token));
    }
    if let Some(id) = tokens.startup_id.as_deref() {
        platform_data.insert(DESKTOP_STARTUP_ID, Value::from(id));
    }
    let reply = if paths.is_empty() {
        connection.call_method(
            Some(bus_name),
            object_path,
            Some(INTERFACE),
            "Activate",
            &(platform_data,),
        )
    } else {
        let uris: Vec<String> = paths.iter().filter_map(|p| super::uris::to_uri(p)).collect();
        connection.call_method(
            Some(bus_name),
            object_path,
            Some(INTERFACE),
            "Open",
            &(uris, platform_data),
        )
    };
    reply
        .map(drop)
        .map_err(|e| format!("the running RustView did not take the request: {e}"))
}
