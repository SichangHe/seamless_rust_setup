//! Ways a newcomer lost work or ran stale code, each on a small project of its own.
mod common;
use common::{Demo, ok};
use std::{fs, os::unix::fs::MetadataExt, time::Duration};

const MAIN: &str = r##"#[cfg_attr(macro2code, derive(serde::Deserialize))]
struct Point {
    x: u8,
}

fn main() {
    let _ = serde_json::from_str::<Point>("{}").map(|p| p.x);
}

#[cfg(test)]
mod tests {
    #[cfg(macro2code)]
    #[tokio::test]
    async fn gated() {
        assert!(serde_json::from_str::<super::Point>(r#"{"x":1,"y":2}"#).is_ok());
    }
}
"##;

/// A test that is only ever compiled from generated code.
fn marked_test(name: &str) -> String {
    format!("#[cfg(macro2code)]\n#[tokio::test]\nasync fn {name}() {{}}\n")
}

#[test]
fn edits_during_a_run_are_kept() {
    let demo = Demo::new("edit", MAIN);
    let cache = demo.dir.join("cold-cache");
    let mut run = demo
        .command(env!("CARGO_BIN_EXE_cargo-macro2code"), &[])
        .env("XDG_CACHE_HOME", &cache)
        .spawn()
        .expect("run");
    // The scratch package appears after the sources were read, long before writing.
    // (the macro crates are built)
    while !cache.join("cargo-macro2code/target").is_dir() && run.try_wait().expect("wait").is_none()
    {
        std::thread::sleep(Duration::from_millis(5));
    }
    demo.edit(
        "src/main.rs",
        "fn main() {",
        "fn main() { // typed during the run",
    );
    let status = run.wait().expect("wait");
    assert!(!status.success(), "wrote over an edit");
    assert!(demo.read("src/main.rs").contains("typed during the run"));
    assert!(!demo.dir.join("src/main.m2c").exists());
}

#[test]
fn writes_replace_files_and_runs_take_turns() {
    let demo = Demo::new("atomic", MAIN);
    let before = fs::metadata(demo.dir.join("src/main.rs"))
        .expect("stat")
        .ino();
    let tool = env!("CARGO_BIN_EXE_cargo-macro2code");
    let mut runs: Vec<_> = (0..3)
        .map(|_| demo.command(tool, &[]).spawn().expect("run"))
        .collect();
    for run in &mut runs {
        assert!(
            run.wait().expect("wait").success(),
            "a concurrent run failed"
        );
    }
    let after = fs::metadata(demo.dir.join("src/main.rs"))
        .expect("stat")
        .ino();
    assert_ne!(before, after, "the source was rewritten in place");
    ok(&demo, tool, &["--check"]);
    assert_eq!(demo.read("src/main.rs").matches("include!").count(), 2);
}

#[test]
fn every_source_file_is_seen() {
    let demo = Demo::new("walk", &format!("mod target;\nmod linked;\n{MAIN}"));
    fs::create_dir_all(demo.dir.join("src/target")).expect("folder");
    fs::write(demo.dir.join("src/target/mod.rs"), marked_test("in_target")).expect("write");
    fs::write(demo.dir.join("linked_from.rs"), marked_test("in_link")).expect("write");
    std::os::unix::fs::symlink("../linked_from.rs", demo.dir.join("src/linked.rs")).expect("link");
    demo.generate();
    let tests = ok(&demo, "cargo", &["test"]);
    assert!(
        tests.contains("in_target ... ok") && tests.contains("in_link ... ok"),
        "{tests}"
    );
    assert!(demo.dir.join("src/linked.rs").is_symlink());
}

#[test]
fn patched_macro_crates_are_not_replaced() {
    let demo = Demo::new("patch", MAIN);
    demo.generate();
    // A patched copy of a macro crate, taken from what Cargo already downloaded.
    let meta = demo
        .command("cargo", &["metadata", "--format-version=1"])
        .output()
        .expect("run");
    let meta: serde_json::Value = serde_json::from_slice(&meta.stdout).expect("JSON");
    let from = meta["packages"]
        .as_array()
        .and_then(|packages| packages.iter().find(|p| p["name"] == "serde_derive"))
        .and_then(|p| p["manifest_path"].as_str())
        .expect("serde_derive");
    let from = std::path::Path::new(from).parent().expect("folder");
    ok(
        &demo,
        "cp",
        &["-r", from.to_str().expect("UTF-8"), "patched"],
    );
    let patch = "\n[patch.crates-io]\nserde_derive = { path = \"patched\" }\n";
    fs::write(demo.dir.join("Cargo.toml"), demo.read("Cargo.toml") + patch).expect("write");
    let (done, text) = demo.tool(&[]);
    assert!(!done && text.contains("serde_derive"), "{text}");
}

#[test]
fn cargo_test_fails_on_anything_stale() {
    let demo = Demo::new("stale", MAIN);
    demo.generate();
    ok(&demo, "cargo", &["test"]);
    let stale = |why: &str, from: &str, to: &str| {
        demo.edit("src/main.rs", from, to);
        let (done, text) = demo.run("cargo", &["test"]);
        assert!(!done && text.contains("cargo macro2code"), "{why}: {text}");
        demo.edit("src/main.rs", to, from);
        ok(&demo, "cargo", &["test"]);
    };
    let derive = "#[cfg_attr(macro2code, derive(serde::Deserialize))]";
    let strict = format!("#[cfg_attr(macro2code, serde(deny_unknown_fields))]\n{derive}");
    stale("attribute above a type", derive, &strict);
    let gate = "#[cfg(macro2code)]";
    stale(
        "attribute above a test",
        gate,
        &format!("#[should_panic]\n    {gate}"),
    );
    let body = "#[cfg(macro2code)]\n    #[tokio::test]\n    async fn gated() {\n        \
                assert!(serde_json::from_str::<super::Point>(r#\"{\"x\":1,\"y\":2}\"#).is_ok());\n    }";
    stale("test commented out", body, &format!("/*{body}*/"));
    let test = "async fn gated() {";
    let added = format!("async fn added() {{}}\n\n    {gate}\n    #[tokio::test]\n    {test}");
    stale("new test", test, &added);
}

#[test]
fn line_endings_and_adopting_again() {
    let plain = "#[derive(Debug, serde::Deserialize)]\nstruct Point {\n    #[serde(default)]\n    \
                 x: u8,\n}\n\n#[tokio::main(flavor = \"current_thread\")]\nasync fn main() {\n    \
                 let _ = serde_json::from_str::<Point>(\"{}\").map(|p| p.x);\n}\n";
    let demo = Demo::new("adopt", plain);
    let tool = env!("CARGO_BIN_EXE_cargo-macro2code");
    ok(&demo, tool, &["adopt"]);
    let once = demo.read("src/main.rs");
    ok(&demo, tool, &["adopt"]);
    assert_eq!(
        once,
        demo.read("src/main.rs"),
        "second adopt changed the source"
    );
    demo.generate();
    // As a fresh clone with `core.autocrlf` would have it.
    for path in ["src/main.rs", "src/main.m2c", "tests/macro2code_check.rs"] {
        let text = demo.read(path).replace('\n', "\r\n");
        fs::write(demo.dir.join(path), text).expect("write");
    }
    ok(&demo, "cargo", &["test"]);
    ok(&demo, tool, &["--check"]);
    demo.edit("src/main.rs", "x: u8,", "x: u16,");
    demo.generate();
    let source = demo.read("src/main.rs");
    assert_eq!(
        source.matches('\n').count(),
        source.matches("\r\n").count(),
        "mixed endings"
    );
}

#[test]
fn features_the_project_turns_on_reach_the_macros() {
    let main = "#[cfg_attr(macro2code, derive(derive_more::Display))]\nstruct Id(u8);\n\n\
                #[cfg(macro2code)]\n#[tokio::main(flavor = \"current_thread\")]\nasync fn main() {\n    #[derive(Debug)]\n    \
                struct Local;\n    println!(\"{Local:?}{}\", Id(1));\n}\n";
    let demo = Demo::new("features", main);
    let manifest = demo
        .read("Cargo.toml")
        .replace(
            "[dependencies]\n",
            "[dependencies]\nderive_more = { version = \"2\", features = [\"debug\", \"display\"] }\n",
        )
        .replace(
            "cfg(macro2code)'.dependencies]\n",
            "cfg(macro2code)'.dependencies]\nderive_more = { version = \"2\", features = [\"display\"] }\n",
        );
    fs::write(demo.dir.join("Cargo.toml"), manifest).expect("write");
    demo.generate();
    ok(&demo, "cargo", &["test"]);
}

#[test]
fn a_users_file_in_place_of_the_check_is_kept() {
    let demo = Demo::new("own-check", MAIN);
    let own = "#[test]\nfn mine() {}\n";
    fs::create_dir_all(demo.dir.join("tests")).expect("create");
    fs::write(demo.dir.join("tests/macro2code_check.rs"), own).expect("write");
    let (ok, text) = demo.tool(&[]);
    assert!(!ok && text.contains("not written by this tool"), "{text}");
    assert_eq!(demo.read("tests/macro2code_check.rs"), own);
}

#[test]
fn a_users_file_in_place_of_generated_code_is_kept() {
    let demo = Demo::new("own-m2c", MAIN);
    let own = "// mine\n";
    fs::write(demo.dir.join("src/main.m2c"), own).expect("write");
    let (ok, text) = demo.tool(&[]);
    assert!(!ok && text.contains("nothing was written"), "{text}");
    assert_eq!(demo.read("src/main.m2c"), own);
    assert_eq!(demo.read("src/main.rs"), MAIN);
}

#[test]
fn a_lifetime_that_starts_a_line_stays_whole() {
    let main = "#[cfg(macro2code)]\n#[tokio::main(flavor = \"current_thread\")]\nasync fn main() {\n    \
                fn same<\n        'a,\n    >(\n        x: &\n        'a str,\n    ) -> &'a str {\n        \
                x\n    }\n    println!(\"{}\", same(\"whole\"));\n}\n";
    let demo = Demo::new("lifetime", main);
    demo.generate();
    ok(&demo, "cargo", &["run"]);
}

#[test]
fn an_edit_in_a_long_item_says_what_to_run() {
    let body = "    println!(\"one of many lines in a long item\");\n".repeat(1000);
    let demo = Demo::new(
        "long",
        &format!(
            "#[cfg(macro2code)]\n#[tokio::main(flavor = \"current_thread\")]\nasync fn main() {{\n{body}    // end\n}}\n"
        ),
    );
    demo.generate();
    ok(&demo, "cargo", &["build"]);
    demo.edit("src/main.rs", "// end", "// changed");
    let (built, text) = demo.run("cargo", &["build"]);
    assert!(!built && text.contains("run `cargo macro2code`"), "{text}");
}
