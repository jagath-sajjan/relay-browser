use percent_encoding::percent_decode_str;
use url::Url;

const PRIVATE: &[&str] = &[
    "auth",
    "authorization",
    "bearer",
    "cookie",
    "credential",
    "credentials",
    "code",
    "csrf",
    "email",
    "jwt",
    "key",
    "apikey",
    "login_token",
    "oauth",
    "otp",
    "pass",
    "passwd",
    "password",
    "private",
    "secret",
    "session",
    "sessionid",
    "signature",
    "sid",
    "token",
    "reset",
    "verify",
];

fn sensitive(part: &str) -> bool {
    let lower = part.to_ascii_lowercase();
    if PRIVATE
        .iter()
        .any(|word| lower.starts_with(word) || lower.ends_with(word))
    {
        return true;
    }
    let digits = part.bytes().filter(u8::is_ascii_digit).count();
    digits >= 6
        || part.len() >= 16 && part.bytes().all(|b| b.is_ascii_hexdigit())
        || part.len() >= 20 && part.is_ascii()
        || [
            "password",
            "secret",
            "bearer",
            "token",
            "apikey",
            "sessionid",
        ]
        .iter()
        .any(|key| lower.contains(key))
}

pub fn portable_key(key: &str) -> bool {
    key.len() <= 48
        && key.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        && !key.split(['-', '_']).any(sensitive)
}

pub fn portable_path(path: &str) -> bool {
    if path.len() > 512 || !path.starts_with('/') || path.contains("//") {
        return false;
    }
    let Ok(text) = percent_decode_str(path).decode_utf8() else {
        return false;
    };
    if text.matches('/').count() != path.matches('/').count() {
        return false;
    }
    text.split('/').all(|segment| {
        segment.len() <= 72
            && !matches!(segment, "." | "..")
            && segment
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '~' | ' '))
            && !segment.split(['-', '_', '.', '~', ' ']).any(sensitive)
    }) && Url::parse(&format!("http://localhost{path}")).is_ok_and(|u| u.path() == path)
}

pub fn page(url: &Url) -> Result<String, &'static str> {
    portable_path(url.path())
        .then(|| url.path().to_owned())
        .ok_or("This path may contain private data")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discards_query_and_fragment_before_recording() {
        let u = Url::parse("http://localhost:4000/café?token=private#password").unwrap();
        assert_eq!(page(&u).unwrap(), "/caf%C3%A9");
        for allowed in [
            "/",
            "/projects/123",
            "/%E6%9D%B1%E4%BA%AC/",
            "/a%20b/page.html",
        ] {
            assert!(portable_path(allowed), "{allowed}");
        }
    }

    #[test]
    fn refuses_ambiguous_or_sensitive_routes() {
        for unsafe_path in [
            "//remote.host",
            "/../foo",
            "/a/./b",
            "/a/%2E%2e/b",
            "/%2fhost",
            "/%255chost",
            "/%EF%BC%9C",
            "/x%00",
            "/e?token=abc",
            "/%74oken/123",
            "/account/a%40b.test",
            "/auth/a",
            "/reset/0123",
            "/abcdef123456",
            "/abcdabcdabcdabcd",
            "/eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9",
            "/code/abcdef",
            "/%FF",
            "/abc#password",
            "/\\host",
        ] {
            assert!(!portable_path(unsafe_path), "{unsafe_path}");
        }
    }

    #[test]
    fn never_use_arbitrary_css_or_form_data() {
        for key in [
            "#css",
            "button[name=x]",
            "abc\\def",
            "passWord",
            "user-email",
            "tokenABC",
            "authTokenHeader",
            "my.session",
            "x-123456",
            "x y",
            "abc'",
        ] {
            assert!(!portable_key(key), "{key}");
        }
        assert!(portable_key("submit-order_1"));
    }
}
