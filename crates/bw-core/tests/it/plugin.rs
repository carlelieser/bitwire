//! Plugin vocabulary: ids, extension names and kinds, capabilities.

use bw_core::plugin::{Capability, ExtensionKind, ExtensionName, PluginId, Risk};

#[test]
fn plugin_ids_are_reverse_dns() {
    for id in ["dev.example.github-releases", "io.x", "a1.b-2.c3"] {
        assert_eq!(id.parse::<PluginId>().expect(id).as_str(), id);
    }
    let longest_label = format!("dev.{}", "a".repeat(63));
    assert!(longest_label.parse::<PluginId>().is_ok());
    let longest = format!("{}.{}.{}", "a".repeat(63), "b".repeat(60), "c".repeat(3));
    assert!(longest.parse::<PluginId>().is_ok(), "128 characters");
    let too_long = format!("{longest}d");
    let label_too_long = format!("dev.{}", "a".repeat(64));
    for id in [
        "example",
        "Dev.example",
        "dev..x",
        "dev.-x",
        "dev.x-",
        "dev.x_y",
        "",
        ".dev.x",
        "__proto__",
        "constructor",
        "dev.x/y",
        "dev:x.y",
        "dev.\"x\"",
        "dev.[x]",
        too_long.as_str(),
        label_too_long.as_str(),
    ] {
        assert!(id.parse::<PluginId>().is_err(), "{id:?} parsed");
    }
}

#[test]
fn the_bitwire_namespace_is_reserved() {
    assert!("bitwire.ntfy".parse::<PluginId>().expect("id").is_reserved());
    assert!(!"dev.bitwire".parse::<PluginId>().expect("id").is_reserved());
    assert!(!"bitwirex.ntfy".parse::<PluginId>().expect("id").is_reserved());
}

#[test]
fn extension_names_are_short_lowercase_words() {
    assert_eq!(ExtensionName::main().as_str(), "main");
    assert!("verify-assets".parse::<ExtensionName>().is_ok());
    assert!("a".repeat(32).parse::<ExtensionName>().is_ok());
    for name in ["", "Main", "a b", "a_b", &"a".repeat(33)] {
        assert!(name.parse::<ExtensionName>().is_err(), "{name:?} parsed");
    }
}

#[test]
fn kinds_and_capabilities_round_trip_their_names() {
    for kind in ExtensionKind::ALL {
        assert_eq!(ExtensionKind::from_name(kind.name()), Some(kind));
    }
    let names: Vec<&str> = ExtensionKind::ALL.iter().map(|kind| kind.name()).collect();
    let section_2 = [
        "resolver",
        "protocol",
        "request-signer",
        "verifier",
        "post-processor",
        "notifier",
        "event-handler",
        "scheduled",
        "ui",
    ];
    assert_eq!(names, section_2);
    assert_eq!(ExtensionKind::from_name("rule"), None);
    for capability in Capability::ALL {
        assert_eq!(Capability::from_name(capability.name()), Some(capability));
    }
    assert_eq!(Capability::from_name("engine.jobs"), Some(Capability::EngineJobs));
    assert_eq!(Capability::Exec.risk(), Risk::High);
    assert_eq!(Capability::Storage.risk(), Risk::Low);
}
