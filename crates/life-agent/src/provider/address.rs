use reqwest::Url;
use std::net::IpAddr;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address(Url);

impl Address {
    pub fn read(typed: &str) -> Option<Self> {
        let typed = typed.trim().trim_end_matches('/');
        if typed.is_empty() || typed.contains(char::is_whitespace) {
            return None;
        }
        let with_scheme = |scheme: &str| Url::parse(&format!("{scheme}://{typed}")).ok();
        let url = if typed.contains("://") {
            Url::parse(typed).ok()?
        } else {
            let is_near = Self(with_scheme("http")?).is_near();
            with_scheme(if is_near { "http" } else { "https" })?
        };
        let is_plain = url.username().is_empty() && url.password().is_none() && url.query().is_none();
        (matches!(url.scheme(), "http" | "https") && url.has_host() && is_plain).then_some(Self(url))
    }

    pub fn text(&self) -> &str {
        self.0.as_str().trim_end_matches('/')
    }

    pub fn place(&self) -> String {
        let host = self.0.host_str().unwrap_or_default();
        self.0.port().map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"))
    }

    pub fn is_on_this_computer(&self) -> bool {
        self.host_ip().map_or(self.0.host_str() == Some("localhost"), |ip| ip.is_loopback())
    }

    pub fn may_carry_a_key(&self) -> bool {
        self.0.scheme() == "https" || self.is_near()
    }

    pub fn root(&self) -> Self {
        let text = self.text();
        Self::read(text.strip_suffix("/v1").unwrap_or(text)).unwrap_or_else(|| self.clone())
    }

    fn is_near(&self) -> bool {
        let is_private = |ip: IpAddr| match ip {
            IpAddr::V4(ip) => ip.is_private() || ip.is_loopback(),
            IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local(),
        };
        let host = self.0.host_str().unwrap_or_default();
        let is_home_name = !host.contains('.') || host.ends_with(".local") || host.ends_with(".lan");
        self.host_ip().map_or(is_home_name, is_private)
    }

    fn host_ip(&self) -> Option<IpAddr> {
        self.0.host_str()?.trim_matches(['[', ']']).parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_address_gets_the_scheme_that_suits_it() {
        for (typed, read) in [
            ("localhost:8080/v1/", "http://localhost:8080/v1"),
            ("192.168.1.5:1234", "http://192.168.1.5:1234"),
            ("api.example.com/v1", "https://api.example.com/v1"),
            ("http://[::1]:9000", "http://[::1]:9000"),
        ] {
            assert_eq!(Address::read(typed).unwrap().text(), read);
        }
        for wrong in
            ["", "two words", "ftp://example.com", "https://me:secret@example.com", "https://a.com?x=1"]
        {
            assert_eq!(Address::read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_key_is_never_sent_unprotected_across_the_internet() {
        let may = |typed: &str| Address::read(typed).unwrap().may_carry_a_key();
        assert!(may("https://api.example.com") && may("http://localhost:1234") && may("http://192.168.0.4"));
        assert!(!may("http://api.example.com") && !may("http://8.8.8.8:1234"));
    }

    #[test]
    fn only_this_computer_counts_as_this_computer() {
        let is_here = |typed: &str| Address::read(typed).unwrap().is_on_this_computer();
        assert!(is_here("localhost:11434") && is_here("127.0.0.1:1234") && is_here("http://[::1]:1"));
        assert!(!is_here("192.168.0.4:1234") && !is_here("api.example.com"));
    }

    #[test]
    fn a_key_belongs_to_one_host_and_port() {
        let place = |typed: &str| Address::read(typed).unwrap().place();
        assert_eq!(place("https://api.openai.com/v1"), "api.openai.com");
        assert_eq!(place("localhost:1234/v1"), "localhost:1234");
        assert_eq!(Address::read("localhost:1234/v1").unwrap().root().text(), "http://localhost:1234");
    }
}
