//! HTTP Basic authentication.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use http::HeaderMap;
use http::header::AUTHORIZATION;
use subtle::ConstantTimeEq as _;

#[derive(Debug, PartialEq, Eq)]
pub enum Auth {
    Granted,
    /// No usable `Authorization: Basic` header: the client is asked for one.
    Missing,
    Wrong,
}

pub fn check(headers: &HeaderMap, user: &str, password: &str) -> Auth {
    let Some((given_user, given_password)) = credentials(headers) else {
        return Auth::Missing;
    };
    // `&` rather than `&&`: both comparisons always run.
    let matches = given_user.ct_eq(user.as_bytes()) & given_password.ct_eq(password.as_bytes());
    if bool::from(matches) {
        Auth::Granted
    } else {
        Auth::Wrong
    }
}

fn credentials(headers: &HeaderMap) -> Option<(Vec<u8>, Vec<u8>)> {
    let value = headers.get(AUTHORIZATION)?.as_bytes();
    let (scheme, encoded) = value.split_at_checked(6)?;
    if !scheme.eq_ignore_ascii_case(b"Basic ") {
        return None;
    }
    let mut decoded = STANDARD.decode(encoded).ok()?;
    let colon = decoded.iter().position(|&byte| byte == b':')?;
    let password = decoded.split_off(colon + 1);
    decoded.truncate(colon);
    Some((decoded, password))
}

#[cfg(test)]
mod tests {
    use super::*;
    use http::HeaderValue;

    fn headers(value: &str) -> HeaderMap {
        let mut map = HeaderMap::new();
        map.insert(AUTHORIZATION, HeaderValue::from_str(value).unwrap());
        map
    }

    fn basic(pair: &str) -> HeaderMap {
        headers(&format!("Basic {}", STANDARD.encode(pair)))
    }

    #[test]
    fn accepts_the_right_pair_only() {
        assert_eq!(
            check(&basic("floccus:secret"), "floccus", "secret"),
            Auth::Granted
        );
        assert_eq!(
            check(&basic("floccus:secre"), "floccus", "secret"),
            Auth::Wrong
        );
        assert_eq!(
            check(&basic("floccus:secrets"), "floccus", "secret"),
            Auth::Wrong
        );
        assert_eq!(
            check(&basic("Floccus:secret"), "floccus", "secret"),
            Auth::Wrong
        );
        assert_eq!(check(&basic(":"), "floccus", "secret"), Auth::Wrong);
    }

    #[test]
    fn password_may_contain_colons() {
        assert_eq!(
            check(&basic("floccus:a:b"), "floccus", "a:b"),
            Auth::Granted
        );
    }

    #[test]
    fn scheme_is_case_insensitive() {
        let value = format!("basic {}", STANDARD.encode("u:p"));
        assert_eq!(check(&headers(&value), "u", "p"), Auth::Granted);
    }

    #[test]
    fn malformed_headers_count_as_missing() {
        assert_eq!(check(&HeaderMap::new(), "u", "p"), Auth::Missing);
        for value in ["Basic", "Basic !!!", "Bearer abc", "Basic dXNlcg=="] {
            assert_eq!(check(&headers(value), "u", "p"), Auth::Missing, "{value}");
        }
    }
}
