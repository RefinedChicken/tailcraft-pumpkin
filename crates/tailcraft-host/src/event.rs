use serde::Deserialize;

/// One JSON line the helper prints on stdout.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HelperEvent {
    #[serde(rename = "type")]
    pub kind: String,
    pub mode: Option<String>,
    pub address: Option<String>,
    pub code: Option<String>,
    pub message: Option<String>,
}

/// Parses one stdout line. Anything that is not a helper event gives `None`.
pub fn parse_event(line: &str) -> Option<HelperEvent> {
    serde_json::from_str(line).ok()
}

#[cfg(test)]
mod tests {
    use super::parse_event;

    #[test]
    fn ready_event() {
        let event = parse_event(r#"{"type":"ready","mode":"host","address":"tcABC"}"#).unwrap();
        assert_eq!(event.kind, "ready");
        assert_eq!(event.mode.as_deref(), Some("host"));
        assert_eq!(event.address.as_deref(), Some("tcABC"));
    }

    #[test]
    fn error_event() {
        let event =
            parse_event(r#"{"type":"error","code":"derp_unreachable","message":"no route"}"#)
                .unwrap();
        assert_eq!(event.kind, "error");
        assert_eq!(event.code.as_deref(), Some("derp_unreachable"));
        assert_eq!(event.message.as_deref(), Some("no route"));
        assert_eq!(event.address, None);
    }

    #[test]
    fn garbage_is_ignored() {
        assert_eq!(parse_event("not json"), None);
        assert_eq!(parse_event(""), None);
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let event = parse_event(r#"{"type":"stopped","extra":1}"#).unwrap();
        assert_eq!(event.kind, "stopped");
    }
}
