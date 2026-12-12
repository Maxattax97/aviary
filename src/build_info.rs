//! Build metadata embedded in the executable.

use serde::Serialize;

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct BuildIdentity<'a> {
    pub version: &'a str,
    pub revision: Option<&'a str>,
    pub source_state: &'a str,
}

fn valid_state(value: Option<&str>) -> &str {
    value
        .filter(|state| matches!(*state, "clean" | "dirty"))
        .unwrap_or("unknown")
}

fn validated_revision(value: Option<&str>) -> Option<&str> {
    value.filter(|revision| {
        matches!(revision.len(), 40 | 64) && revision.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

pub fn current() -> BuildIdentity<'static> {
    BuildIdentity {
        version: env!("CARGO_PKG_VERSION"),
        revision: validated_revision(option_env!("AVIARY_BUILD_REVISION")),
        source_state: valid_state(option_env!("AVIARY_BUILD_STATE")),
    }
}

pub fn from_service(value: &serde_json::Value) -> Option<BuildIdentity<'_>> {
    let version = value.get("version")?.as_str()?;
    if version.is_empty()
        || version.len() > 128
        || !version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
    {
        return None;
    }
    let revision = validated_revision(value.get("revision").and_then(serde_json::Value::as_str));
    Some(BuildIdentity {
        version,
        revision,
        source_state: if revision.is_some() {
            valid_state(
                value
                    .get("source_state")
                    .and_then(serde_json::Value::as_str),
            )
        } else {
            "unknown"
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revision_is_full_hex_or_unknown() {
        let revision = "a".repeat(40);
        assert_eq!(validated_revision(Some(&revision)), Some(revision.as_str()));
        assert_eq!(validated_revision(Some("abc123")), None);
        assert_eq!(validated_revision(Some(&"x".repeat(40))), None);
        assert_eq!(validated_revision(None), None);
        assert_eq!(valid_state(Some("clean")), "clean");
        assert_eq!(valid_state(Some("dirty")), "dirty");
        assert_eq!(valid_state(Some("invented")), "unknown");
        assert_eq!(valid_state(None), "unknown");
        assert!(!current().version.is_empty());
        assert_eq!(
            from_service(&serde_json::json!({"version":"1.2.3","revision":"abc"}))
                .expect("version")
                .revision,
            None
        );
        assert!(from_service(&serde_json::json!({"version":"bad\nversion"})).is_none());
    }
}
