use bitwire_desktop::clipboard::CopiedLink;
use bitwire_desktop::clipboard::links::copied_links;

fn listed() -> Vec<String> {
    ["iso", "zip", "7z"].map(str::to_owned).to_vec()
}

fn found(text: &str) -> Vec<CopiedLink> {
    copied_links(text, &listed())
}

#[test]
fn a_link_to_a_file_of_a_listed_extension_comes_with_its_name_and_host() {
    assert_eq!(
        found("https://mirror.example:8080/pub/ubuntu%2024.iso"),
        [CopiedLink {
            url: "https://mirror.example:8080/pub/ubuntu%2024.iso".to_owned(),
            filename: "ubuntu 24.iso".to_owned(),
            host: "mirror.example:8080".to_owned(),
        }]
    );
}

#[test]
fn case_does_not_matter_in_the_link_or_in_the_list() {
    assert_eq!(
        copied_links("HTTPS://X.EXAMPLE/File.ISO", &["Iso".to_owned()]).len(),
        1
    );
}

#[test]
fn an_extension_not_listed_or_none_is_nothing() {
    for text in [
        "https://x.example/page.html",
        "https://x.example/download",
        "https://x.example/",
    ] {
        assert_eq!(found(text), [], "{text}");
    }
    assert_eq!(copied_links("https://x.example/file.iso", &[]), []);
}

#[test]
fn only_the_path_counts_never_the_query_or_the_fragment() {
    assert_eq!(found("https://x.example/get?file=a.iso"), []);
    assert_eq!(found("https://x.example/a.iso?token=1#top").len(), 1);
}

#[test]
fn only_the_schemes_the_engine_downloads_count() {
    assert_eq!(found("http://x.example/a.zip").len(), 1);
    let others = [
        "ftp://x.example/a.zip",
        "sftp://x.example/a.zip",
        "file:///tmp/a.zip",
    ];
    for text in others
        .into_iter()
        .chain(["javascript:alert(1)//a.zip", "/Users/me/a.zip"])
    {
        assert_eq!(found(text), [], "{text}");
    }
}

#[test]
fn each_line_is_a_link_and_each_link_comes_once() {
    let links = found("https://a.example/1.iso\r\n\r\nhttps://b.example/2.zip\nhttps://a.example/1.iso\n");

    let names: Vec<&str> = links.iter().map(|link| link.filename.as_str()).collect();
    assert_eq!(names, ["1.iso", "2.zip"]);
}

#[test]
fn any_line_that_is_something_else_makes_it_nothing() {
    let texts = [
        "get https://a.example/1.iso now",
        "https://a.example/1.iso\nhttps://a.example/page.html",
        "https://a.example/1.iso\nnotes",
        "  \n ",
    ];
    for text in texts {
        assert_eq!(found(text), [], "{text:?}");
    }
}

#[test]
fn a_text_too_long_to_be_a_few_links_is_nothing() {
    let many: Vec<String> = (0..101)
        .map(|index| format!("https://a.example/{index}.iso"))
        .collect();
    let hundred: Vec<String> = (0..100)
        .map(|index| format!("https://a.example/{index}.iso"))
        .collect();

    assert_eq!(found(&many.join("\n")), []);
    assert_eq!(found(&hundred.join("\n")).len(), 100);
    assert_eq!(
        found(&format!("https://a.example/{}.iso", "a".repeat(70_000))),
        []
    );
}

#[test]
fn a_name_whose_escapes_are_broken_stays_as_it_is() {
    assert_eq!(found("https://a.example/100%.iso")[0].filename, "100%.iso");
}
