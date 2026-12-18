// SPDX-License-Identifier: GPL-3.0-or-later
//! Read the XDG Settings portal without blocking the GUI thread.
//! Unknown/missing settings leave the last known appearance unchanged.
use std::time::Duration;
use zbus::wire::Variant;

const DEST: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.portal.Settings";
const KEY: (&str, &str) = ("org.freedesktop.appearance", "color-scheme");

fn decode(value: &Variant<'_>) -> Option<bool> {
    // ReadOne returns one D-Bus variant; legacy Read can nest a second.
    let value = match value {
        Variant::Variant(inner) => inner.as_ref(),
        other => other,
    };
    match value {
        Variant::U32(1) => Some(true),
        Variant::U32(0 | 2) => Some(false),
        _ => None,
    }
}

async fn read() -> Option<bool> {
    let connection = zbus::Connection::session().await.ok()?;
    let result = connection
        .call_method(Some(DEST), PATH, Some(INTERFACE), "ReadOne", &KEY)
        .await;
    let message = match result {
        Ok(message) => message,
        Err(zbus::Error::MethodError(name, _, _))
            if name.as_str() == "org.freedesktop.DBus.Error.UnknownMethod" =>
        {
            connection
                .call_method(Some(DEST), PATH, Some(INTERFACE), "Read", &KEY)
                .await
                .ok()?
        }
        Err(_) => return None,
    };
    let body = message.body();
    let value: Variant<'_> = body.deserialize().ok()?;
    decode(&value)
}

pub async fn query() -> Option<bool> {
    // Include connection setup and the fallback in the deadline.
    tokio::time::timeout(Duration::from_secs(3), read())
        .await
        .ok()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interprets_portal_values() {
        assert_eq!(decode(&Variant::U32(0)), Some(false));
        assert_eq!(decode(&Variant::U32(1)), Some(true));
        assert_eq!(decode(&Variant::U32(2)), Some(false));
        assert_eq!(decode(&Variant::U32(3)), None);
        assert_eq!(decode(&Variant::Bool(true)), None);
        assert_eq!(
            decode(&Variant::Variant(Box::new(Variant::U32(1)))),
            Some(true)
        );
        assert_eq!(
            decode(&Variant::Variant(Box::new(Variant::U32(2)))),
            Some(false)
        );
        assert_eq!(
            decode(&Variant::Variant(Box::new(Variant::Variant(Box::new(
                Variant::U32(1)
            ))))),
            None
        );
    }
}
