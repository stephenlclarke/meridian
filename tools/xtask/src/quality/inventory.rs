use crate::Result;
use std::{fs, process::Command};
#[test]
fn no_interpreter_sources_or_build_steps() -> Result<()> {
    let root = crate::root();
    let out = Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .current_dir(&root)
        .output()?;
    assert!(out.status.success() && !out.stdout.is_empty());
    let suffix = regex::Regex::new(
        r"(?i)(\.(py[cdhiopwxz]?|ipynb|pxd|pxi|py\.bak)|(^|/)(pyproject\.toml|pipfile(\.lock)?|pyvenv\.cfg|\.python-version|poetry\.lock|uv\.lock|\.coveragerc|requirements[^/]*\.txt))$",
    )?;
    let invocation = regex::Regex::new(
        r"(?i)(?:^|[^a-z0-9_])(?:python(?:[23](?:\.[0-9]+)?)?|pip[3]?|pypy[3]?|setup-python|pytest)(?:$|[^a-z0-9_])",
    )?;
    // Also catch tools without a filename extension, including local scripts.
    let scripts = Command::new("git")
        .args([
            "grep",
            "--untracked",
            "-IlEi",
            "-e",
            "^#!.*(python|pypy|pytest|/pip[0-9]*([[:space:]]|$))",
            "--",
        ])
        .current_dir(&root)
        .output()?;
    assert_eq!(
        scripts.status.code(),
        Some(1),
        "unexpected interpreter headers or search error: {}{}",
        String::from_utf8_lossy(&scripts.stdout),
        String::from_utf8_lossy(&scripts.stderr),
    );
    let mut files = 0;
    for path in std::str::from_utf8(&out.stdout)?.split_terminator('\0') {
        assert!(!suffix.is_match(path), "interpreter source {path}");
        if path.starts_with(".github/workflows/")
            || path.ends_with(".sh")
            || path.ends_with(".ps1")
            || path.ends_with(".cmd")
            || path.ends_with(".bash")
            || path.ends_with(".zsh")
            || path.ends_with(".command")
            || path.ends_with(".bat")
            || path.ends_with("Makefile")
        {
            let script = fs::read_to_string(root.join(path))?;
            assert!(!invocation.is_match(&script), "interpreter step in {path}");
            files += 1;
        }
    }
    assert!(files > 3);
    Ok(())
}
