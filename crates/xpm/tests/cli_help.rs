use std::process::Command;

fn output(args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_xpm"))
        .args(args)
        .output()
        .expect("run xpm help");
    assert!(
        output.status.success(),
        "xpm {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn repair_is_discoverable_from_help_outputs() {
    let top = output(&["--help"]);
    assert!(
        top.contains("Verify or repair installed files"),
        "top-level help must mention repair:\n{top}"
    );

    let check = output(&["check", "--help"]);
    assert!(
        check.contains("--repair"),
        "check --help must document --repair:\n{check}"
    );

    let usage = output(&["usage", "check"]);
    assert!(
        usage.contains("--repair") && usage.contains("Rebuild"),
        "usage check must document --repair:\n{usage}"
    );

    let commands = output(&["usage", "commands"]);
    assert!(
        commands.contains("check --repair"),
        "usage commands must list the repair entry:\n{commands}"
    );
}
