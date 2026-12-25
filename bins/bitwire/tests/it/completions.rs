use crate::support::{Unreachable, run_with};

/// Each shell's script, by a mark only that shell's script has.
const SHELLS: [(&str, &str); 4] = [
    ("bash", "complete -F _bitwire"),
    ("zsh", "#compdef bitwire"),
    ("fish", "complete -c bitwire"),
    (
        "powershell",
        "Register-ArgumentCompleter -Native -CommandName 'bitwire'",
    ),
];

#[tokio::test]
async fn each_shell_gets_its_script_on_stdout_without_the_engine() {
    for (shell, mark) in SHELLS {
        let ran = run_with(&["completions", shell], |_| Unreachable).await;

        assert_eq!((ran.code, ran.err.as_str()), (0, ""), "{shell}");
        assert!(ran.out.contains(mark), "{shell}: {}", ran.out);
        assert!(ran.out.ends_with('\n'), "{shell}");
    }
}

#[tokio::test]
async fn the_scripts_complete_commands_and_flags() {
    for (shell, _) in SHELLS {
        let ran = run_with(&["completions", shell], |_| Unreachable).await;

        for word in ["completions", "limit", "no-spawn", "on-duplicate"] {
            assert!(ran.out.contains(word), "{shell} lacks {word}");
        }
    }
}

#[tokio::test]
async fn another_shell_or_none_is_a_usage_error() {
    let elvish = run_with(&["completions", "elvish"], |_| Unreachable).await;
    let none = run_with(&["completions"], |_| Unreachable).await;

    assert_eq!((elvish.code, elvish.out.as_str()), (2, ""));
    assert!(
        elvish.err.starts_with("error: invalid value 'elvish'"),
        "{}",
        elvish.err
    );
    assert_eq!((none.code, none.out.as_str()), (2, ""));
}
