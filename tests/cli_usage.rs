use std::{collections::BTreeSet, process::Command};

fn help(args: &[&str]) -> Vec<u8> {
    let output = Command::new(env!("CARGO_BIN_EXE_igata"))
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "help arguments {args:?}");
    assert!(output.stderr.is_empty(), "help stderr for {args:?}");
    output.stdout
}

#[test]
fn help_aliases_report_the_same_public_usage() {
    let baseline = help(&[]);
    for alias in ["help", "--help", "-h"] {
        assert_eq!(help(&[alias]), baseline, "help alias {alias}");
    }
    let usage = std::str::from_utf8(&baseline).unwrap();

    // Check advertised subcommands, not the exact order of every flag.
    let mut commands = BTreeSet::new();
    for line in usage.lines() {
        if let Some(rest) = line.strip_prefix("igata ") {
            let group = rest.split_whitespace().next().unwrap();
            commands.extend(group.split('|'));
        }
    }
    for required in [
        "compile",
        "capi",
        "link-dylink",
        "inspect",
        "reflect",
        "wit",
        "link-component",
        "component",
        "run",
        "bench",
        "init",
        "fetch",
        "build",
        "generate",
        "bindgen",
        "test",
        "package",
        "update-check",
        "api-diff",
    ] {
        assert!(commands.contains(required), "missing help for {required}");
    }

    // Optional commands are advertised even when features are disabled.
    for (command, feature) in [
        ("link-dylink", "components"),
        ("wit", "wit"),
        ("link-component", "components"),
        ("component", "components"),
    ] {
        let prefix = format!("igata {command} ");
        let suffix = format!("(requires {feature})");
        let line = usage
            .lines()
            .find(|line| line.starts_with(&prefix))
            .unwrap_or_else(|| panic!("missing help for {command}"));
        assert!(line.ends_with(&suffix), "{line}");
    }
}
