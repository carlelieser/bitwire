//! Opening a web address in the default browser. The page may ask for any
//! address, so the shell checks it again: only `http` and `https` with a
//! host open (PLUGINS §7.5).

use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;
use url::Url;

/// Longer than any address a browser keeps whole.
const MAX_LINK_BYTES: usize = 8 * 1024;

/// Opens `url` in the default browser when it is a web address.
#[tauri::command]
pub fn open_web_link(app: AppHandle, url: String) -> Result<(), String> {
    let link = web_link(&url)?;
    app.opener()
        .open_url(link.as_str(), None::<&str>)
        .map_err(|error| {
            format!(
                "Bitwire can't open {}: {error}.",
                link.host_str().unwrap_or_default()
            )
        })
}

fn web_link(text: &str) -> Result<Url, String> {
    if text.len() > MAX_LINK_BYTES {
        return Err(format!(
            "The link is longer than {MAX_LINK_BYTES} bytes, so Bitwire doesn't open it."
        ));
    }
    let link = Url::parse(text).map_err(|_| "That isn't a web address Bitwire can open.".to_owned())?;
    let is_web =
        matches!(link.scheme(), "http" | "https") && link.host_str().is_some_and(|host| !host.is_empty());
    if !is_web {
        return Err(format!(
            "Bitwire opens only web links (http or https), not {}: links.",
            link.scheme()
        ));
    }
    if has_user_info(&link) {
        return Err(format!(
            "Bitwire doesn't open links that carry a user name or password, as this one to {} does.",
            link.host_str().unwrap_or_default()
        ));
    }
    Ok(link)
}

/// `https://github.com@evil.com/` reads as GitHub but goes to `evil.com`.
fn has_user_info(link: &Url) -> bool {
    !link.username().is_empty() || link.password().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_web_address_opens() {
        assert_eq!(
            web_link("https://github.com/bitwire").map(String::from),
            Ok("https://github.com/bitwire".to_owned())
        );
        assert!(web_link("http://ntfy.sh/topic").is_ok());
    }

    #[test]
    fn other_schemes_are_refused_by_name() {
        for (link, scheme) in [
            ("javascript:alert(1)", "javascript"),
            ("file:///etc/passwd", "file"),
            ("bitwire://add", "bitwire"),
        ] {
            let refusal = web_link(link).unwrap_err();
            assert!(refusal.contains(&format!("not {scheme}:")), "{refusal}");
        }
    }

    #[test]
    fn a_user_name_or_password_is_refused_naming_the_real_host() {
        for link in [
            "https://github.com@evil.com/",
            "https://user:pass@example.com/",
            "http://:secret@example.com/",
        ] {
            let refusal = web_link(link).unwrap_err();
            assert!(refusal.contains("user name or password"), "{refusal}");
        }
        assert!(
            web_link("https://github.com@evil.com/")
                .unwrap_err()
                .contains("to evil.com")
        );
    }

    /// One case of `links` in `api/plugin-ui-cases.json`, which the client reads too.
    #[derive(serde::Deserialize)]
    struct LinkCase {
        about: String,
        url: String,
        opens: bool,
        place: Option<String>,
    }

    #[derive(serde::Deserialize)]
    struct Cases {
        links: Vec<LinkCase>,
    }

    /// Where the confirmation says a link goes: the host, and its port when the address gives one.
    fn place_of(link: &Url) -> String {
        let host = link.host_str().unwrap_or_default();
        link.port()
            .map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"))
    }

    #[test]
    fn links_open_as_the_shared_cases_say() {
        let cases: Cases = serde_json::from_str(include_str!("../../../api/plugin-ui-cases.json"))
            .expect("the shared cases are JSON");
        assert!(!cases.links.is_empty());
        for case in cases.links {
            let opened = web_link(&case.url);
            assert_eq!(opened.is_ok(), case.opens, "{}: {}", case.about, case.url);
            if let Ok(link) = opened {
                assert_eq!(Some(place_of(&link)), case.place, "{}", case.about);
            }
        }
    }

    #[test]
    fn text_that_is_no_address_and_a_flood_are_refused() {
        assert!(web_link("not a link").is_err());
        assert!(
            web_link(&format!("https://example.com/{}", "a".repeat(MAX_LINK_BYTES)))
                .unwrap_err()
                .contains("longer than")
        );
    }
}
