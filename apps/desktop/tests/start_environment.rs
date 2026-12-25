//! A start takes its activation token while it has one thread, before GDK
//! has opened a display, and nothing it starts inherits either variable
//! (ARCHITECTURE §10.1). It holds what a reading cannot:
//! - `take_activation_token`'s debug assertion of one thread, after GTK's
//!   library constructors have run;
//! - that GTK 3.24's constructor leaves `DESKTOP_STARTUP_ID` set for `run`
//!   to read;
//! - that every variable that is set is removed.
//!
//! It runs without libtest, whose threads would break the take's contract.
//! `main` re-runs this binary once per case, with the variables set, and each
//! process takes the token as its first statement, as `run` does. The child
//! spawns `env` to see what a child inherits.
//!
//! It answers nextest's `--list --format terse` and `<name> --exact`, and
//! runs on Linux only: elsewhere it lists no test.

#![allow(
    unsafe_code,
    reason = "take_activation_token is unsafe; each process calls it first, while it has one thread. \
              GDK's default display is read through its C binding, which opens nothing"
)]

use std::io::Write as _;
use std::process::ExitCode;

const NAME: &str = "a_start_takes_its_token_before_gtk_and_no_child_inherits_it";

fn main() -> ExitCode {
    #[cfg(target_os = "linux")]
    // SAFETY: the first statement of main; no other thread exists yet.
    let given = unsafe { bitwire_desktop::activation::take_activation_token() };
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["--list", ..] => list(&arguments),
        #[cfg(target_os = "linux")]
        ["--child"] => linux::child(&given),
        _ => run(&arguments),
    }
}

/// nextest's listing: this test on Linux, none ignored.
fn list(arguments: &[&str]) -> ExitCode {
    if !cfg!(target_os = "linux") || arguments.contains(&"--ignored") {
        return ExitCode::SUCCESS;
    }
    match writeln!(std::io::stdout(), "{NAME}: test") {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// nextest runs `<name> --nocapture --exact`; a plain run gives no name.
fn run(arguments: &[&str]) -> ExitCode {
    let name = arguments.iter().find(|argument| !argument.starts_with("--"));
    if name.is_some_and(|name| *name != NAME) {
        return ExitCode::SUCCESS;
    }
    run_cases()
}

#[cfg(target_os = "linux")]
fn run_cases() -> ExitCode {
    linux::parent()
}

#[cfg(not(target_os = "linux"))]
fn run_cases() -> ExitCode {
    ExitCode::SUCCESS
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io::Write as _;
    use std::process::{Command, ExitCode};

    use bitwire_desktop::activation::Given;

    const WAYLAND: &str = "XDG_ACTIVATION_TOKEN";
    const X11: &str = "DESKTOP_STARTUP_ID";

    /// A case: its name, the variables its process starts with, and what
    /// the take gives.
    type Case = (
        &'static str,
        &'static [(&'static str, &'static str)],
        &'static str,
    );

    const CASES: &[Case] = &[
        (
            "both, Wayland's first",
            &[
                (WAYLAND, "gnome-shell/Bitwire QU/2817-0-qa-guest_TIME12345"),
                (X11, "x11-id_TIME1234"),
            ],
            "true",
        ),
        // GTK's constructor copies DESKTOP_STARTUP_ID and leaves it set; it
        // unsets it only when it opens its display.
        ("X11's alone", &[(X11, "x11-id_TIME1234")], "true"),
        ("refused, still removed", &[(WAYLAND, "tab\tbetween")], "rejected"),
        ("empty, still removed", &[(WAYLAND, "")], "false"),
    ];

    /// Re-runs this binary for each case and checks what its child says.
    pub fn parent() -> ExitCode {
        let this = std::env::current_exe().expect("this test's own path");
        let failures: Vec<String> = CASES
            .iter()
            .filter_map(|&(case, variables, token)| {
                let mut command = Command::new(&this);
                command.arg("--child").env_remove(WAYLAND).env_remove(X11);
                for &(name, value) in variables {
                    command.env(name, value);
                }
                let output = command.output().expect("this test re-run as a child");
                let said = String::from_utf8_lossy(&output.stdout);
                let expected =
                    format!("token={token}\ngdk=loaded\ngtk=3\ngdk_display=none\ninherited=none\n");
                (!output.status.success() || said != expected).then(|| {
                    format!(
                        "{case}: expected {expected:?}, the child said {said:?} ({}), stderr: {}",
                        output.status,
                        String::from_utf8_lossy(&output.stderr)
                    )
                })
            })
            .collect();
        assert!(
            failures.is_empty(),
            "{NAME}:\n{}\nA child that panicked in take_activation_token found more than one thread: its \
             message names them. `X11's alone` saying token=false means GTK's constructor unset \
             DESKTOP_STARTUP_ID: ARCHITECTURE §10.1's reading of gdk/gdk.c no longer holds.",
            failures.join("\n"),
            NAME = super::NAME
        );
        ExitCode::SUCCESS
    }

    /// What this process took, whether GTK's library is loaded with no
    /// display open yet, and which variable a child of it inherits.
    pub fn child(given: &Given) -> ExitCode {
        let token = match given {
            Given::Token(_) => "true",
            Given::Rejected => "rejected",
            Given::None => "false",
        };
        let said = format!(
            "token={token}\ngdk={}\ngtk={}\ngdk_display={}\ninherited={}\n",
            if is_gdk_loaded() { "loaded" } else { "missing" },
            gtk::major_version(),
            if has_default_display() { "open" } else { "none" },
            inherited()
        );
        match std::io::stdout().write_all(said.as_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        }
    }

    /// Whether GDK, whose constructor copies `DESKTOP_STARTUP_ID`, was
    /// loaded with this process, so its constructor ran before `main`.
    fn is_gdk_loaded() -> bool {
        std::fs::read_to_string("/proc/self/maps").is_ok_and(|maps| maps.contains("libgdk-3"))
    }

    /// Whether GDK has a default display: none until GTK opens one, which is
    /// when it unsets `DESKTOP_STARTUP_ID`.
    fn has_default_display() -> bool {
        // SAFETY: takes no argument and only reads GDK's display manager; it
        // needs no GTK initialisation and opens no display.
        !unsafe { gtk::gdk::ffi::gdk_display_get_default() }.is_null()
    }

    /// The token variables a child of this process sees, or `none`.
    fn inherited() -> String {
        let Ok(output) = Command::new("env").output() else {
            return "unknown: env did not run".to_owned();
        };
        let seen = String::from_utf8_lossy(&output.stdout);
        let names: Vec<&str> = [WAYLAND, X11]
            .into_iter()
            .filter(|name| seen.lines().any(|line| line.starts_with(&format!("{name}="))))
            .collect();
        if names.is_empty() {
            "none".to_owned()
        } else {
            names.join(",")
        }
    }
}
