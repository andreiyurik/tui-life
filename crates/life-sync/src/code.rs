use crate::error::{Error, Result};
use iroh::{EndpointAddr, EndpointId, SecretKey, TransportAddr};
use qrcode::{Color, EcLevel, QrCode};
use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::str::FromStr;

const START: &str = "LIFE:";
const MOST_ADDRESSES: usize = 3;
const SECRET_BYTES: usize = 16;
const QUIET_ZONE: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    pub(crate) id: EndpointId,
    pub(crate) secret: String,
    pub(crate) at: Vec<SocketAddr>,
}

pub(crate) fn fresh_secret() -> String {
    SecretKey::generate().to_bytes()[..SECRET_BYTES].iter().map(|byte| format!("{byte:02X}")).collect()
}

pub(crate) fn address(id: EndpointId, at: &[SocketAddr]) -> EndpointAddr {
    EndpointAddr::from_parts(id, at.iter().copied().map(TransportAddr::Ip))
}

fn distance_from_home(address: IpAddr) -> u8 {
    match address {
        IpAddr::V4(address) => match address.octets() {
            [192, 168, ..] => 0,
            [10, ..] => 1,
            [172, 16..=31, ..] => 3,
            _ => 2,
        },
        IpAddr::V6(_) => 4,
    }
}

impl Code {
    pub(crate) fn new(id: EndpointId, secret: String, at: &[SocketAddr]) -> Self {
        let mut at: Vec<SocketAddr> = at.iter().copied().filter(SocketAddr::is_ipv4).collect();
        at.sort_by_key(|address| distance_from_home(address.ip()));
        at.truncate(MOST_ADDRESSES);
        Self { id, secret, at }
    }

    pub fn dots(&self) -> Vec<Vec<bool>> {
        let Ok(code) = QrCode::with_error_correction_level(self.to_string(), EcLevel::L) else {
            return Vec::new();
        };
        let width = code.width();
        let full = width + 2 * QUIET_ZONE;
        let mut dots = vec![vec![false; full]; full];
        for (index, color) in code.to_colors().into_iter().enumerate() {
            dots[index / width + QUIET_ZONE][index % width + QUIET_ZONE] = color == Color::Dark;
        }
        dots
    }
}

impl fmt::Display for Code {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{START}{}/{}", self.id.to_z32().to_uppercase(), self.secret)?;
        self.at.iter().try_for_each(|address| write!(formatter, "/{address}"))
    }
}

impl FromStr for Code {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let text: String = text.to_ascii_uppercase().split_whitespace().collect();
        let mut parts = text.split_once(START).ok_or(Error::NotACode)?.1.split('/');
        let id = parts.next().ok_or(Error::NotACode)?.to_ascii_lowercase();
        let id = EndpointId::from_z32(&id).map_err(|_| Error::NotACode)?;
        let secret = parts.next().ok_or(Error::NotACode)?.to_owned();
        if secret.len() != 2 * SECRET_BYTES || !secret.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(Error::NotACode);
        }
        let at = parts.map(str::parse).collect::<std::result::Result<Vec<SocketAddr>, _>>();
        Ok(Self::new(id, secret, &at.map_err(|_| Error::NotACode)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(at: &[&str]) -> Code {
        let at: Vec<SocketAddr> = at.iter().map(|address| address.parse().unwrap()).collect();
        Code::new(SecretKey::generate().public(), fresh_secret(), &at)
    }

    #[test]
    fn a_code_reads_back_the_same_even_in_small_letters() {
        let code = code(&["192.168.1.5:41234", "10.0.0.2:9"]);
        let text = code.to_string();
        assert_eq!(text.parse::<Code>().unwrap(), code);
        assert_eq!(format!(" {}\n", text.to_lowercase()).parse::<Code>().unwrap(), code);
        let (start, end) = text.split_at(40);
        assert_eq!(format!("life devices join {start}\n  {end}").parse::<Code>().unwrap(), code);
    }

    #[test]
    fn a_code_stays_small_enough_for_a_terminal_of_24_lines() {
        let code = code(&["192.168.100.105:41234", "[fe80::1]:5", "172.16.100.102:41234", "10.0.0.2:9"]);
        assert_eq!(code.at.len(), 3);
        assert!(code.dots().len() <= 46, "{}", code.dots().len());
    }

    #[test]
    fn the_address_at_home_comes_before_those_of_containers_and_vpns() {
        let code = code(&["172.17.0.1:9", "100.84.0.3:9", "172.18.0.1:9", "192.168.1.5:9"]);
        let at: Vec<String> = code.at.iter().map(ToString::to_string).collect();
        assert_eq!(at, ["192.168.1.5:9", "100.84.0.3:9", "172.17.0.1:9"]);
    }

    #[test]
    fn other_texts_are_not_codes() {
        let good = code(&[]).to_string();
        let long = format!("{good}00");
        let place = format!("{good}/nowhere");
        for text in ["", "LIFE:", "https://example.com", &good[..good.len() - 1], &long, &place] {
            assert!(matches!(text.parse::<Code>(), Err(Error::NotACode)), "{text}");
        }
    }
}
