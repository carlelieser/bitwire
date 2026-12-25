//! Kept typed until written, so each destination writes it its own way.

use url::Url;

use crate::filename::cut_to;

const HOST_MARK: &str = "[host]";

/// Never a scheme, port, path, query, or sign-in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogHost(String);

impl LogHost {
    pub fn of(url: &Url) -> Option<Self> {
        url.host_str().map(|host| Self(host.to_owned()))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Said(String),
    Host(LogHost),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning(Vec<Part>);

impl Warning {
    pub fn said(text: impl Into<String>) -> Self {
        Self(vec![Part::Said(text.into())])
    }

    #[must_use]
    pub fn then(mut self, text: impl Into<String>) -> Self {
        self.0.push(Part::Said(text.into()));
        self
    }

    #[must_use]
    pub fn host(mut self, host: LogHost) -> Self {
        self.0.push(Part::Host(host));
        self
    }

    pub fn logged(&self) -> String {
        self.written(|host| &host.0)
    }

    pub fn diagnostic(&self) -> String {
        self.written(|_| HOST_MARK)
    }

    #[must_use]
    pub fn within(self, bytes: usize) -> Self {
        let mut left = bytes;
        let mut kept = Vec::new();
        for part in self.0 {
            let part = match part {
                Part::Said(text) => Part::Said(cut_to(&text, left).to_owned()),
                Part::Host(host) if host.0.len() <= left => Part::Host(host),
                Part::Host(_) => break,
            };
            left -= part.logged_len();
            kept.push(part);
        }
        Self(kept)
    }

    fn written<'a>(&'a self, host: impl Fn(&'a LogHost) -> &'a str) -> String {
        let parts = self.0.iter().map(|part| match part {
            Part::Said(text) => text.as_str(),
            Part::Host(name) => host(name),
        });
        parts.collect()
    }
}

impl Part {
    fn logged_len(&self) -> usize {
        match self {
            Self::Said(text) => text.len(),
            Self::Host(host) => host.0.len(),
        }
    }
}

impl From<String> for Warning {
    fn from(text: String) -> Self {
        Self::said(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naming_a_host() -> Warning {
        let url = Url::parse("https://user:pass@files.example.com:8443/a/b.iso?token=1").expect("a link");
        let host = LogHost::of(&url).expect("a host");
        Warning::said("job 01 waits for ").host(host).then(" to answer")
    }

    #[test]
    fn the_log_names_the_host_alone_and_a_report_writes_its_mark() {
        let warning = naming_a_host();

        assert_eq!(warning.logged(), "job 01 waits for files.example.com to answer");
        assert_eq!(warning.diagnostic(), "job 01 waits for [host] to answer");
    }

    #[test]
    fn a_warning_is_cut_at_a_character_and_a_host_that_does_not_fit_is_left_out() {
        let cut = Warning::said("añb").within(2);
        let short = naming_a_host().within(20);

        assert_eq!(cut.logged(), "a");
        assert_eq!(short.logged(), "job 01 waits for ");
        assert_eq!(short.diagnostic(), "job 01 waits for ");
    }
}
