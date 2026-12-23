//! Which country this machine's internet connection is in, from its public IP address
//! (in a crisis when no country is set, and with `chat --locate`). One request to api.country.is, a free open-source service that says it
//! keeps no logs. It sees the IP address and a generic User-Agent; nothing the user wrote goes with it. Only the two-letter code is kept: the address in the answer is dropped.

use crate::fetch::Fetcher;

const SERVICE: &str = "https://api.country.is/";

/// The service, or the user's own copy of it (`PEESO_COUNTRY_SERVICE`).
pub fn service() -> String {
    std::env::var("PEESO_COUNTRY_SERVICE").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| SERVICE.into())
}

/// The country code in `{"ip":"…","country":"NZ"}`.
pub fn parse(json: &str) -> Option<String> {
    let after = json.split_once("\"country\"")?.1.trim_start().strip_prefix(':')?.trim_start();
    let code = after.strip_prefix('"')?.split_once('"')?.0;
    (code.len() == 2 && code.bytes().all(|b| b.is_ascii_alphabetic())).then(|| code.to_uppercase())
}

/// `None` with the network off, or when the service doesn't know.
pub fn look_up(fetcher: &mut dyn Fetcher) -> Option<String> {
    let page = fetcher.fetch_json(&service()).ok()?;
    parse(&String::from_utf8_lossy(&page.html))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetch::{Page, Refusal};

    struct Fake(Result<&'static str, Refusal>);

    impl Fetcher for Fake {
        fn fetch(&mut self, _: &str) -> Result<Page, Refusal> {
            Err(Refusal::BadUrl)
        }
        fn fetch_json(&mut self, url: &str) -> Result<Page, Refusal> {
            assert_eq!(url, SERVICE, "nothing may be added to the address");
            match &self.0 {
                Ok(s) => Ok(Page { url: url.into(), html: s.as_bytes().to_vec() }),
                Err(_) => Err(Refusal::Network("off".into())),
            }
        }
    }

    #[test]
    fn keeps_only_a_valid_code() {
        assert_eq!(look_up(&mut Fake(Ok(r#"{"ip":"203.0.113.9","country":"nz"}"#))).as_deref(), Some("NZ"));
        for bad in ["", "<html>", "{}", r#"{"country":null}"#, r#"{"country":"New Zealand"}"#, r#"{"country":"1!"}"#] {
            assert_eq!(look_up(&mut Fake(Ok(bad))), None, "{bad}");
        }
        assert_eq!(look_up(&mut Fake(Err(Refusal::BadUrl))), None);
    }
}
