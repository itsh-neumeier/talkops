/// Compares without short-circuiting on the first differing byte.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_eq_works() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
    }
}

/// Resource URLs carry credentials. Keep them out of HTTP trace spans.
pub fn trace_uri(uri: &axum::http::Uri) -> String {
    let mut parts: Vec<_> = uri.path().split('/').collect();
    if parts.get(1) == Some(&"provisioning")
        && matches!(parts.get(2), Some(&"gs" | &"pb"))
        && parts.len() > 4
    {
        parts[4] = "REDACTED";
        return parts.join("/");
    }
    uri.to_string()
}

#[cfg(test)]
mod trace_tests {
    #[test]
    fn resource_credentials_do_not_enter_traces() {
        let uri = "/provisioning/gs/7c2f80000111/secret/assets/id?extra=secret"
            .parse()
            .unwrap();
        assert_eq!(
            super::trace_uri(&uri),
            "/provisioning/gs/7c2f80000111/REDACTED/assets/id"
        );
    }
}
