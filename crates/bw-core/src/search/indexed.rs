//! What search reads of a job (FEATURES F-3.4): its name and its input as
//! a person would read it.

use percent_encoding::percent_decode_str;
use url::Url;

use super::search_words;
use crate::locator::Locator;

/// The search words of a job named `name` with `input`.
pub fn job_words(name: &str, input: &Locator) -> Vec<String> {
    search_words(&format!("{name} {}", input_text(input)))
}

/// A URL with its path and query decoded and its host in Unicode, a
/// magnet decoded, or a file's path.
fn input_text(input: &Locator) -> String {
    match input {
        Locator::Url(url) => url_text(url),
        Locator::Magnet(magnet) => decoded(magnet.as_str()),
        Locator::File(path) => path.to_string_lossy().into_owned(),
    }
}

fn url_text(url: &Url) -> String {
    let host = url.host_str().map(|host| idna::domain_to_unicode(host).0);
    let port = url.port().map(|port| port.to_string());
    let query = url.query().map(decoded);
    let parts = [host, port, Some(decoded(url.path())), query];
    let mut text = url.scheme().to_owned();
    for part in parts.into_iter().flatten() {
        text.push(' ');
        text.push_str(&part);
    }
    text
}

fn decoded(text: &str) -> String {
    percent_decode_str(text).decode_utf8_lossy().into_owned()
}
