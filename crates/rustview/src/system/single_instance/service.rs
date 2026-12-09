//! `org.freedesktop.Application` (Desktop Entry spec, "D-Bus Activation"), served by the primary instance: `Activate` brings the
//! window to the front, `Open` opens files, `ActivateAction` is not offered (the desktop file declares no actions).

use super::inbox::{self, Request};
use super::uris;
use std::collections::HashMap;
use zbus::zvariant::{OwnedValue, Value};

/// The keys of `platform_data` (`activation-token`: Wayland, `desktop-startup-id`: X11).
pub const ACTIVATION_TOKEN: &str = "activation-token";
pub const DESKTOP_STARTUP_ID: &str = "desktop-startup-id";

pub struct Service;

#[allow(
    clippy::needless_pass_by_value,
    clippy::unused_self,
    reason = "zbus's interface macro hands the arguments over by value and calls the methods on the served object"
)]
#[zbus::interface(name = "org.freedesktop.Application")]
impl Service {
    fn activate(&self, platform_data: HashMap<String, OwnedValue>) {
        tracing::info!("[SingleInstance] Another start asks to bring the window to the front");
        inbox::submit(request(Vec::new(), &platform_data));
    }

    fn open(&self, uris: Vec<String>, platform_data: HashMap<String, OwnedValue>) {
        let mut paths = Vec::with_capacity(uris.len());
        for uri in &uris {
            match uris::to_path(std::ffi::OsStr::new(uri), std::path::Path::new("/")) {
                Ok(path) if path.is_absolute() => paths.push(path),
                Ok(_) => tracing::warn!("[SingleInstance] A forwarded path is not absolute; it is skipped"),
                Err(reason) => tracing::warn!(%reason, "[SingleInstance] A forwarded address is skipped"),
            }
        }
        tracing::info!(
            files = paths.len(),
            skipped = uris.len() - paths.len(),
            "[SingleInstance] Another start forwards files"
        );
        inbox::submit(request(paths, &platform_data));
    }

    fn activate_action(
        &self,
        action_name: String,
        parameter: Vec<OwnedValue>,
        platform_data: HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<()> {
        drop((parameter, platform_data));
        Err(zbus::fdo::Error::NotSupported(format!(
            "RustView has no action {action_name:?}"
        )))
    }
}

fn request(paths: Vec<std::path::PathBuf>, platform_data: &HashMap<String, OwnedValue>) -> Request {
    let text = |key: &str| {
        platform_data
            .get(key)
            .and_then(|value| match &**value {
                Value::Str(s) => Some(s.as_str().to_owned()),
                _ => None,
            })
            .filter(|s| !s.is_empty())
    };
    Request {
        paths,
        activation_token: text(ACTIVATION_TOKEN),
        startup_id: text(DESKTOP_STARTUP_ID),
        forwarded: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_platform_data_gives_the_tokens() {
        let mut data = HashMap::new();
        data.insert(
            ACTIVATION_TOKEN.to_owned(),
            OwnedValue::try_from(Value::from("tok")).expect("value"),
        );
        data.insert(
            DESKTOP_STARTUP_ID.to_owned(),
            OwnedValue::try_from(Value::from("")).expect("value"),
        );
        data.insert("other".to_owned(), OwnedValue::from(7u32));
        let r = request(vec!["/a.jpg".into()], &data);
        assert_eq!(r.activation_token.as_deref(), Some("tok"));
        assert_eq!(r.startup_id, None);
        assert!(r.forwarded);
    }
}
