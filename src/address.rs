use std::net::{Ipv4Addr, Ipv6Addr};

use url::{Host, Url};

pub const MAX_URL_BYTES: usize = 4096;
const LOCAL_ONLY: &str = "Use localhost, 127.0.0.1 or [::1] over HTTP or HTTPS";

pub fn open(input: &str) -> Result<Url, &'static str> {
    let input = input.trim();
    if input.starts_with("localhost:") || !input.contains("://") {
        parse(&format!("http://{input}"))
    } else {
        parse(input)
    }
}

pub fn parse(input: &str) -> Result<Url, &'static str> {
    if input.len() > MAX_URL_BYTES || input.chars().any(|c| c.is_control() || c == '\\') {
        return Err("Invalid address or too long");
    }
    let url = Url::parse(input).map_err(|_| LOCAL_ONLY)?;
    let local = match url.host() {
        Some(Host::Domain(name)) => name == "localhost",
        Some(Host::Ipv4(ip)) => ip == Ipv4Addr::LOCALHOST,
        Some(Host::Ipv6(ip)) => ip == Ipv6Addr::LOCALHOST,
        None => false,
    };
    if !local || !matches!(url.scheme(), "http" | "https") || url.port() == Some(0) {
        return Err(LOCAL_ONLY);
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Remove credentials from the address");
    }
    if url.as_str().len() > MAX_URL_BYTES {
        return Err("Address too long");
    }
    Ok(url)
}

pub fn origin(url: &Url) -> String {
    url.origin().ascii_serialization()
}

pub fn destination(input: &str, original: &str) -> Result<String, &'static str> {
    let input = input.trim();
    if !input.is_empty() && input.bytes().all(|b| b.is_ascii_digit()) {
        let port = input
            .parse::<u16>()
            .ok()
            .filter(|p| *p > 0)
            .ok_or("Invalid port")?;
        let mut url = parse(original)?;
        url.set_port(Some(port)).map_err(|_| "Invalid port")?;
        return Ok(origin(&url));
    }
    let url = open(input)?;
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() || input.contains('@')
    {
        return Err("Use only an origin or port");
    }
    Ok(origin(&url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_loopback_and_preserves_page_text() {
        for input in ["localhost:3000", "https://[::1]:8123", "127.0.0.1:8080"] {
            let url = open(input).unwrap();
            assert_eq!(parse(url.as_str()).unwrap(), url);
        }
        let url = open("localhost:3300/café?name=東京#tab").unwrap();
        assert_eq!(url.path(), "/caf%C3%A9");
        assert_eq!(origin(&url), "http://localhost:3300");
        assert_eq!(url.fragment(), Some("tab"));
    }

    #[test]
    fn rejects_nonlocal_navigation_and_credentials() {
        for input in [
            "https://localhost.example.org",
            "http://localhost@external.test",
            "http://other@localhost/",
            "http://user:pass@127.0.0.1",
            "file:///tmp/view",
            "file://localhost",
            "data:text/html,text",
            "javascript:alert(1)",
            "http://[::ffff:127.0.0.1]",
            "http://192.168.1.1",
            "http://127.0.0.1:0",
            "http://localhost/\\outside",
            "http://local\nhost/",
            "https://localhost:99999",
        ] {
            assert!(open(input).is_err(), "{input}");
        }
        assert!(parse(&format!("http://localhost/{}", "a".repeat(MAX_URL_BYTES))).is_err());
    }

    #[test]
    fn remaps_only_to_local_origins() {
        let original = "https://[::1]:3000";
        assert_eq!(
            destination("4100", original),
            Ok("https://[::1]:4100".into())
        );
        assert_eq!(
            destination("localhost:81/", original),
            Ok("http://localhost:81".into())
        );
        for bad in [
            "",
            "0",
            "99999",
            "localhost:8/foo",
            "localhost?x",
            "localhost#x",
            "https://@localhost",
            "other.test",
        ] {
            assert!(destination(bad, original).is_err(), "{bad}");
        }
    }
}
