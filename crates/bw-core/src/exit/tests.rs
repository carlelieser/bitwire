use super::*;

#[test]
fn each_refusal_is_told_by_its_status() {
    assert_eq!(Refusal::of_status(3), Some(Refusal::AlreadyRunning));
    assert_eq!(Refusal::of_status(65), Some(Refusal::NewerDatabase));
    assert_eq!(Refusal::of_status(78), Some(Refusal::InvalidSettings));
    assert_eq!(Refusal::of_status(79), Some(Refusal::InvalidPolicy));
    assert_eq!(Refusal::of_status(80), Some(Refusal::DataFolderForeign));
    assert_eq!(Refusal::of_status(81), Some(Refusal::DataFolderNotPrivate));
    assert_eq!(Refusal::of_status(82), Some(Refusal::DataFolderUnkept));
    assert_eq!(Refusal::of_status(83), Some(Refusal::OthersCanChange));
    assert_eq!(Refusal::of_status(84), Some(Refusal::DataFolderPathNotUnicode));
    assert_eq!(Refusal::of_status(85), None);
    assert_eq!(Refusal::of_status(1), None);
    assert_eq!(Refusal::of_status(-1), None);
}

const PATH: &str = "/home/me/.local/share/bitwire";

fn marked(kind: Refusal, depth: Option<usize>) -> Refused {
    Refused {
        depth,
        ..Refused::new(Some(kind), "Permission denied (os error 13)")
    }
}

#[test]
fn a_refused_data_folder_is_worded_with_the_folder_the_client_asked_for() {
    let sentence =
        |refusal: Refusal| refusal.data_folder_sentence(Path::new(PATH), Some(&marked(refusal, None)));

    let table = [
        (
            Refusal::DataFolderForeign,
            "Bitwire can't use its data folder, /home/me/.local/share/bitwire, because it belongs to another user of this computer.",
        ),
        (
            Refusal::DataFolderNotPrivate,
            "Bitwire didn't start because it couldn't make its data folder, /home/me/.local/share/bitwire, private to your account: Permission denied (os error 13).",
        ),
        (
            Refusal::DataFolderUnkept,
            "Bitwire didn't start because its data folder, /home/me/.local/share/bitwire, is on a drive that can't keep it private to your account. Choose a folder on another drive.",
        ),
        (
            Refusal::OthersCanChange,
            "Bitwire didn't start because other people on this computer can change its data folder, /home/me/.local/share/bitwire. Choose a folder inside your home folder, or have its permissions set so only your account can change it.",
        ),
    ];
    for (refusal, expected) in table {
        assert_eq!(sentence(refusal).as_deref(), Some(expected), "{refusal:?}");
    }
    assert_eq!(sentence(Refusal::InvalidSettings), None);
}

/// P-144: no path, whatever the client asked for or the engine marked.
#[test]
fn a_data_folder_path_that_is_not_unicode_is_worded_without_a_path() {
    let sentence = Refusal::DataFolderPathNotUnicode.data_folder_sentence(
        Path::new(PATH),
        Some(&marked(Refusal::DataFolderPathNotUnicode, None)),
    );

    assert_eq!(
        sentence.as_deref(),
        Some(
            "Bitwire didn't start because the name of its data folder, or of a folder on the way to it, has characters Bitwire can't read. Rename that folder, or choose another data folder."
        )
    );
}

/// P-134 for a link above the folder, both paths in full, the link
/// rebuilt from the folder by its depth; P-83 for the folder itself, the
/// link its path ends in included (E1, E2).
#[test]
fn a_link_of_another_users_above_the_folder_is_named_beside_it() {
    let path = Path::new(PATH);
    let above = marked(Refusal::ForeignLinkAbove, Some(2));

    let of_link = Refusal::ForeignLinkAbove.data_folder_sentence(path, Some(&above));
    let of_folder = Refusal::DataFolderForeign
        .data_folder_sentence(path, Some(&marked(Refusal::DataFolderForeign, None)));

    assert_eq!(
        of_link.as_deref(),
        Some(
            "Bitwire can't use its data folder, /home/me/.local/share/bitwire, because /home/me/.local, on the way to it, is a link another user of this computer controls. Choose a folder inside your home folder, or have that link removed."
        )
    );
    assert_eq!(
        of_folder.as_deref(),
        Some(
            "Bitwire can't use its data folder, /home/me/.local/share/bitwire, because it belongs to another user of this computer."
        )
    );
}

/// The line holds the link's depth, never a path (A-140), and the link
/// read back is rebuilt from the folder asked for.
#[test]
fn a_link_above_is_marked_by_its_kind_and_its_depth_and_read_back() {
    let refused = marked(Refusal::ForeignLinkAbove, Some(2));

    let line = refused.line();
    let read = Refused::read(&line).0.expect("the line reads back");

    assert!(
        line.ends_with(
            "\"kind\":\"foreign_link_above\",\"reason\":\"Permission denied (os error 13)\",\"depth\":2}"
        ),
        "{line}"
    );
    assert!(!line.contains('/'), "{line}");
    assert_eq!(
        read.link_above(Path::new(PATH)),
        Some(Path::new("/home/me/.local"))
    );
    assert!(
        !settings("x").line().contains("depth"),
        "no depth but for a link above"
    );
}

#[test]
fn a_depth_past_the_root_or_at_the_folder_itself_names_no_link() {
    let at = |depth| {
        marked(Refusal::ForeignLinkAbove, Some(depth))
            .link_above(Path::new(PATH))
            .map(Path::to_owned)
    };

    assert_eq!(at(5), Some("/".into()));
    assert_eq!(at(6), None);
    assert_eq!(at(0), None);
    assert_eq!(
        marked(Refusal::ForeignLinkAbove, None).link_above(Path::new(PATH)),
        None
    );
}

#[test]
fn a_data_folder_refusal_is_marked_by_its_code() {
    let line = |kind| marked(kind, None).line();

    assert!(line(Refusal::DataFolderUnkept).contains("\"kind\":\"data_folder_unkept\""));
    assert!(line(Refusal::OthersCanChange).contains("\"kind\":\"others_can_change\""));
}

fn settings(reason: &str) -> Refused {
    Refused::new(Some(Refusal::InvalidSettings), reason)
}

#[test]
fn a_refusal_is_read_from_the_first_line_only() {
    let refused = settings("config.toml: line 1\n  per_jobs is not a setting");
    let said = format!("{}\nbitwired: warning: x\n", refused.line());
    let late = format!(
        "bitwired: notice: /a/config.toml is not read\n{}\n",
        refused.line()
    );

    assert_eq!(Refused::read(&said), (Some(refused), "bitwired: warning: x\n"));
    assert_eq!(Refused::read(&late), (None, late.as_str()));
    assert_eq!(Refused::read("bitwired: invalid settings: x\n").0, None);
}

#[test]
fn a_reason_that_holds_a_marked_line_stays_inside_its_own() {
    let forged = Refused::new(Some(Refusal::NewerDatabase), "forged");
    let refused = settings(&format!("x\n{}\n", forged.line()));
    let said = format!(
        "{}\nbitwired: invalid settings: {}\n",
        refused.line(),
        refused.reason
    );

    assert!(!refused.line().contains('\n'), "{}", refused.line());
    assert_eq!(Refused::read(&said).0, Some(refused));
}

#[test]
fn a_long_reason_is_cut_so_its_line_stays_within_what_a_client_keeps() {
    let refused = settings(&"\u{1}".repeat(100_000));

    let line = refused.line();

    assert!(line.len() <= 8 * 1024, "{} bytes", line.len());
    let read = Refused::read(&line).0.expect("the line reads back");
    assert_eq!(read.kind, Some(Refusal::InvalidSettings));
    assert_eq!(read.reason, format!("{}…", "\u{1}".repeat(REASON_CAP)));
}

#[test]
fn a_kind_this_version_does_not_know_keeps_its_reason() {
    let said = "bitwired: refused: {\"kind\":\"disk_full\",\"reason\":\"/d: no space\"}\n";

    let read = Refused::read(said).0.expect("a refusal");

    assert_eq!(read.kind, Some(Refusal::Unknown));
    assert_eq!(read.reason, "/d: no space");
}

/// The depth is a field of the line's own, beside `kind`, as `target` and
/// `part` are, never inside the kind (#553, the Architect's ruling): the
/// whole line, exactly.
#[test]
fn a_link_aboves_depth_sits_beside_its_kind_in_the_marked_line() {
    let line = marked(Refusal::ForeignLinkAbove, Some(2)).line();

    let fields: serde_json::Value =
        serde_json::from_str(line.strip_prefix(MARK).expect("marked")).expect("JSON");

    assert_eq!(
        line,
        "bitwired: refused: {\"kind\":\"foreign_link_above\",\"reason\":\"Permission denied (os error 13)\",\"depth\":2}"
    );
    assert_eq!(fields["kind"], "foreign_link_above");
    assert_eq!(fields["depth"], 2);
}
