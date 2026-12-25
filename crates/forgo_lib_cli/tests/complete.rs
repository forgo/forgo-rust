//! Completion: the engine, what each shell's script is answered, and the
//! scripts themselves (run in bash; syntax-checked in zsh and fish where
//! installed).

mod common;

use common::{spec, words};
use forgo_lib_cli::complete::{Shell, candidates, respond, script, split_line};

fn values(w: &[&str]) -> Vec<String> {
    candidates(&spec(), &words(w))
        .into_iter()
        .map(|c| c.value)
        .collect()
}

#[test]
fn what_comes_next() {
    // Subcommands, not hidden ones, with prefixes.
    assert_eq!(values(&[""]), ["hide", "reveal"]);
    assert_eq!(values(&["r"]), ["reveal"]);
    // Options in force: the command's and the globals; given ones left out.
    assert_eq!(
        values(&["hide", "--"]),
        [
            "--verbose",
            "--color",
            "--out",
            "--rate",
            "--level",
            "--force",
            "--help"
        ]
    );
    assert_eq!(values(&["hide", "-o", "x", "--o"]), Vec::<String>::new());
    assert_eq!(
        values(&["--"]),
        ["--verbose", "--color", "--help", "--version"]
    );
    assert_eq!(values(&["hide", "--f"]), ["--force"]);
    // Values: choices after the option, attached, or short.
    assert_eq!(values(&["--color", ""]), ["auto", "always", "never"]);
    assert_eq!(values(&["--color", "a"]), ["auto", "always"]);
    assert_eq!(values(&["--color=n"]), ["--color=never"]);
    assert_eq!(values(&["hide", "a", "b", "--level", ""]), ["fast", "best"]);
    // A value with no choices (a file): nothing, so the shell lists files.
    assert!(values(&["hide", "-o", ""]).is_empty());
    assert!(values(&["hide", ""]).is_empty());
    // After a value, subcommands again.
    assert_eq!(values(&["--color", "never", ""]), ["hide", "reveal"]);
    // After `--`, only values.
    assert!(values(&["hide", "--", "--"]).is_empty());
}

#[test]
fn answers_in_each_shells_format() {
    let r = |shell, args: &[&str]| respond(&spec(), shell, &words(args));
    // Bash: the line up to the cursor; only what follows `=` replaced.
    assert_eq!(r(Shell::Bash, &["forgo-demo hi"]), "hide\n");
    assert_eq!(r(Shell::Bash, &["forgo-demo "]), "hide\nreveal\n");
    assert_eq!(r(Shell::Bash, &["forgo-demo --color=al"]), "always\n");
    assert_eq!(
        r(Shell::Bash, &["forgo-demo 'hide' --fo"]),
        "force\n".replace("force", "--force")
    );
    // Zsh: words; descriptions after a colon, colons in words escaped.
    assert_eq!(
        r(Shell::Zsh, &["forgo-demo", "h"]),
        "hide:Hide a file in a picture\n"
    );
    // Fish and PowerShell: a tab before the description.
    assert_eq!(
        r(Shell::Fish, &["forgo-demo", "hide", "--fo"]),
        "--force\tOverwrite the output\n"
    );
    assert_eq!(
        r(Shell::PowerShell, &["forgo-demo re"]),
        "reveal\tGet a file back out\n"
    );
    assert_eq!(r(Shell::Bash, &[]), "");
}

#[test]
fn lines_split_as_a_shell_splits_them() {
    assert_eq!(split_line("a b  c"), ["a", "b", "c"]);
    assert_eq!(split_line("a b "), ["a", "b", ""]);
    assert_eq!(
        split_line("a 'b c' \"d \\\"e\\\"\" f\\ g"),
        ["a", "b c", "d \"e\"", "f g"]
    );
    assert_eq!(split_line(""), [""]);
    assert_eq!(split_line("a 'unclosed"), ["a", "unclosed"]);
}

#[test]
fn shell_names() {
    for sh in Shell::ALL {
        assert_eq!(sh.name().parse::<Shell>(), Ok(sh));
    }
    assert_eq!("pwsh".parse::<Shell>(), Ok(Shell::PowerShell));
    assert!("tcsh".parse::<Shell>().is_err());
}

fn have(shell: &str) -> bool {
    std::process::Command::new(shell)
        .arg("-c")
        .arg("true")
        .output()
        .is_ok_and(|o| o.status.success())
}

/// The bash script, run: it passes the line up to the cursor and reads
/// one candidate a line. The program is a shell function here that
/// records what it was given.
#[test]
fn the_bash_script_works() {
    if !have("bash") {
        eprintln!("no bash: skipped");
        return;
    }
    let s = script(Shell::Bash, "forgo-demo");
    let test = format!(
        "{s}\nforgo-demo() {{ printf '%s|' \"$@\"; printf '\\ntwo words\\n'; }}\n\
         COMP_LINE='forgo-demo hide --co'; COMP_POINT=18\n\
         _forgo_demo_complete\n\
         printf '[%s]' \"${{COMPREPLY[@]}}\"\n"
    );
    let out = std::process::Command::new("bash")
        .arg("-c")
        .arg(&test)
        .output()
        .unwrap();
    // Only the line up to the cursor, as one word; one candidate a line.
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "[--forgo-complete|bash|--|forgo-demo hide --|][two words]",
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn the_other_scripts_parse() {
    for (shell, sh, flag) in [
        (Shell::Zsh, "zsh", "-n"),
        (Shell::Fish, "fish", "--no-execute"),
    ] {
        if !have(sh) {
            eprintln!("no {sh}: skipped");
            continue;
        }
        let path = std::env::temp_dir().join(format!("forgo-cli-{}-{sh}", std::process::id()));
        std::fs::write(&path, script(shell, "forgo-demo")).unwrap();
        let out = std::process::Command::new(sh)
            .arg(flag)
            .arg(&path)
            .output()
            .unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(
            out.status.success(),
            "{sh}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let ps = script(Shell::PowerShell, "forgo-demo");
    assert!(ps.contains("Register-ArgumentCompleter -Native -CommandName 'forgo-demo'"));
}
