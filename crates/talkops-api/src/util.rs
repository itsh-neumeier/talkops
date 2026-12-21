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

/// URI for HTTP trace spans. Resource URLs carry credentials in the path and
/// queries carry keys, sign-in codes or phone numbers, so both stay out.
pub fn trace_uri(uri: &axum::http::Uri) -> String {
    let mut parts: Vec<_> = uri.path().split('/').collect();
    if parts.get(1) == Some(&"provisioning") {
        let secret = match parts.get(2) {
            Some(&"gs" | &"pb") => 4,
            Some(&"cisco") if parts.get(3) == Some(&"directory") => 5,
            _ => return uri.path().to_owned(),
        };
        if let Some(part) = parts.get_mut(secret) {
            *part = "REDACTED";
        }
    }
    parts.join("/")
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
        for (uri, logged) in [
            (
                "/provisioning/events?event=on_hook&key=secret",
                "/provisioning/events",
            ),
            (
                "/provisioning/cisco/directory/phone/secret?name=x",
                "/provisioning/cisco/directory/phone/REDACTED",
            ),
            (
                "/provisioning/805ec0aabbcc.cfg",
                "/provisioning/805ec0aabbcc.cfg",
            ),
            (
                "/api/v1/auth/oidc/callback?code=secret&state=secret",
                "/api/v1/auth/oidc/callback",
            ),
            ("/api/v1/phones", "/api/v1/phones"),
        ] {
            assert_eq!(super::trace_uri(&uri.parse().unwrap()), logged);
        }
    }
}
