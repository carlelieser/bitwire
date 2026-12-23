//! The typed refusal for each manifest defect (PLUGINS §3.1).

use crate::support;

use bw_plugin_host::manifest::{Manifest, ManifestErrorKind};

fn refusal(text: &str) -> (ManifestErrorKind, String) {
    let error = Manifest::parse(text).expect_err("refused");
    (error.kind, error.path)
}

/// How a refusal case changes the plugin table.
enum Edit {
    Whole(&'static str),
    Replace(&'static str, &'static str),
    Append(&'static str),
}

const PLUGIN_DEFECTS: [(Edit, ManifestErrorKind, &str); 9] = [
    (Edit::Whole("[plugin\n"), ManifestErrorKind::Syntax, ""),
    (Edit::Whole("x = 1"), ManifestErrorKind::MissingKey, "plugin"),
    (
        Edit::Replace("dev.example.test", "Example"),
        ManifestErrorKind::InvalidId,
        "plugin.id",
    ),
    (
        Edit::Replace("1.0.0\"\napi", "one\"\napi"),
        ManifestErrorKind::InvalidVersion,
        "plugin.version",
    ),
    (
        Edit::Replace("name = \"Test\"\n", ""),
        ManifestErrorKind::MissingKey,
        "plugin.name",
    ),
    (
        Edit::Append("icon = \"x\""),
        ManifestErrorKind::UnknownKey,
        "plugin.icon",
    ),
    (Edit::Append("[extra]"), ManifestErrorKind::UnknownKey, "extra"),
    (
        Edit::Replace("name = \"Test\"", "name = 3"),
        ManifestErrorKind::WrongType,
        "plugin.name",
    ),
    (
        Edit::Append("homepage = \"ftp://x\""),
        ManifestErrorKind::InvalidUrl,
        "plugin.homepage",
    ),
];

#[test]
fn each_plugin_table_defect_has_its_kind() {
    let plugin = support::plugin_table();
    for (edit, kind, path) in PLUGIN_DEFECTS {
        let text = match edit {
            Edit::Whole(text) => text.to_owned(),
            Edit::Replace(from, to) => plugin.replace(from, to),
            Edit::Append(line) => format!("{plugin}\n{line}"),
        };
        assert_eq!(refusal(&text), (kind, path.to_owned()), "{text}");
    }
}

const EXTENSION_DEFECTS: [(&str, ManifestErrorKind, &str); 13] = [
    (
        "kind = \"protocol\"\nmatch = [\"x://*\"]",
        ManifestErrorKind::UnknownKind,
        "extension[0].kind",
    ),
    (
        "kind = \"resolver\"",
        ManifestErrorKind::NoDispatch,
        "extension[0].kind",
    ),
    (
        "kind = \"resolver\"\nmatch = [\"github.com/*\"]",
        ManifestErrorKind::InvalidGlob,
        "extension[0].match[0]",
    ),
    (
        "kind = \"resolver\"\nmime = [\"nzb\"]",
        ManifestErrorKind::InvalidMime,
        "extension[0].mime[0]",
    ),
    (
        "kind = \"resolver\"\nextensions = [\"nzb\"]",
        ManifestErrorKind::InvalidFileExtension,
        "extension[0].extensions[0]",
    ),
    (
        "kind = \"resolver\"\nmagnet = true\nresolve-again-depth = 4",
        ManifestErrorKind::AboveMaximum,
        "extension[0].resolve-again-depth",
    ),
    (
        "kind = \"resolver\"\nmagnet = true\ninterval = \"6h\"",
        ManifestErrorKind::KeyNotForKind,
        "extension[0].interval",
    ),
    (
        "kind = \"resolver\"\nmagnet = true\ncolour = 1",
        ManifestErrorKind::UnknownKey,
        "extension[0].colour",
    ),
    (
        "kind = \"notifier\"\nname = \"Main\"",
        ManifestErrorKind::InvalidName,
        "extension[0].name",
    ),
    (
        "kind = \"scheduled\"\ninterval = \"1m\"",
        ManifestErrorKind::BelowMinimum,
        "extension[0].interval",
    ),
    (
        "kind = \"scheduled\"\ninterval = \"soon\"",
        ManifestErrorKind::InvalidDuration,
        "extension[0].interval",
    ),
    (
        "kind = \"event-handler\"\nevents = [\"job.exploded\"]",
        ManifestErrorKind::UnknownEvent,
        "extension[0].events",
    ),
    (
        "kind = \"post-processor\"\nscope = \"queue\"",
        ManifestErrorKind::InvalidScope,
        "extension[0].scope",
    ),
];

#[test]
fn each_extension_defect_has_its_kind() {
    for (body, kind, path) in EXTENSION_DEFECTS {
        assert_eq!(
            refusal(&support::with_extension(body)),
            (kind, path.to_owned()),
            "{body}"
        );
    }
}

#[test]
fn a_second_extension_of_a_kind_and_name_is_refused() {
    let twice = format!(
        "{}\n[[extension]]\nkind = \"notifier\"\n",
        support::with_extension("kind = \"notifier\"")
    );
    assert_eq!(
        refusal(&twice),
        (ManifestErrorKind::DuplicateExtension, "extension[1]".to_owned())
    );
    let two_ui = format!(
        "{}\n[[extension]]\nkind = \"ui\"\nname = \"b\"\n",
        support::with_extension("kind = \"ui\"")
    );
    assert_eq!(refusal(&two_ui).0, ManifestErrorKind::DuplicateExtension);
}

const CAPABILITY_DEFECTS: [(&str, ManifestErrorKind, &str); 9] = [
    (
        "[capabilities]\nteleport = {}",
        ManifestErrorKind::UnknownCapability,
        "capabilities.teleport",
    ),
    (
        "[capabilities]\nnetwork = true",
        ManifestErrorKind::WrongType,
        "capabilities.network",
    ),
    (
        "[capabilities]\nnetwork = { hosts = [\"http://x\"] }",
        ManifestErrorKind::InvalidGlob,
        "capabilities.network.hosts[0]",
    ),
    (
        "[capabilities]\nstorage = { quota = \"17MiB\" }",
        ManifestErrorKind::AboveMaximum,
        "capabilities.storage.quota",
    ),
    (
        "[capabilities]\nengine = { jobs = \"all\" }",
        ManifestErrorKind::InvalidAccess,
        "capabilities.engine.jobs",
    ),
    (
        "[capabilities]\nexec = { programs = [\"/bin/sh\"] }",
        ManifestErrorKind::InvalidName,
        "capabilities.exec.programs[0]",
    ),
    (
        "[capabilities]\ncredentials = { keys = [\"a\"] }",
        ManifestErrorKind::MissingKey,
        "capabilities.credentials.purpose",
    ),
    (
        "[limits]\nmemory = \"512MiB\"",
        ManifestErrorKind::AboveMaximum,
        "limits.memory",
    ),
    (
        "[limits]\ntimeout = \"2h\"",
        ManifestErrorKind::AboveMaximum,
        "limits.timeout",
    ),
];

#[test]
fn each_capability_and_limit_defect_has_its_kind() {
    let plugin = support::plugin_table();
    for (body, kind, path) in CAPABILITY_DEFECTS {
        let text = format!("{plugin}\n{body}");
        assert_eq!(refusal(&text), (kind, path.to_owned()), "{body}");
    }
}

#[test]
fn oversized_values_are_refused() {
    let long = "a".repeat(1025);
    let text = format!("{}\ndescription = \"{long}\"", support::plugin_table());
    assert_eq!(
        refusal(&text),
        (ManifestErrorKind::TooLong, "plugin.description".to_owned())
    );
    let padded = format!("{}\n#{}", support::plugin_table(), " ".repeat(64 * 1024));
    assert_eq!(refusal(&padded).0, ManifestErrorKind::TooLarge);
}

#[test]
fn the_test_packages_manifest_parses() {
    Manifest::parse(support::RESOLVER_MANIFEST).expect("parses");
}

#[test]
fn deep_nesting_within_the_size_limit_is_refused_not_overflowed() {
    let depth = 30_000;
    let arrays = format!("a = {}{}", "[".repeat(depth), "]".repeat(depth));
    assert!(arrays.len() <= 64 * 1024);
    assert_eq!(refusal(&arrays).0, ManifestErrorKind::Syntax);
    let tables = format!("a = {}1{}", "{b = ".repeat(10_000), "}".repeat(10_000));
    assert!(tables.len() <= 64 * 1024);
    assert_eq!(refusal(&tables).0, ManifestErrorKind::Syntax);
}

#[test]
fn deep_dotted_keys_within_the_size_limit_are_refused_not_overflowed() {
    let path = vec!["a"; 32_000].join(".");
    for text in [format!("{path} = 1"), format!("[{path}]")] {
        assert!(text.len() <= 64 * 1024);
        assert!(Manifest::parse(&text).is_err());
    }
}
