//! Rewrite iterator chains into `for` loops, see `README.md`.
#![feature(rustc_private)]
extern crate rustc_driver;
extern crate rustc_hir;
extern crate rustc_interface;
extern crate rustc_middle;
extern crate rustc_span;

mod apply;
mod find;
mod place;

use std::process::ExitCode;

const USAGE: &str = "usage:
  style_cost find PROJECT OUT_DIR
      List iterator chains into OUT_DIR/places.json; needs env `CARGO_TARGET_DIR` unused by PROJECT before.
  style_cost apply OUT_DIR/places.json PROJECT (all | ids FILE | fraction F SEED)
      Rewrite PROJECT in place; print the IDs of the rewritten places.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let words: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    let result = match words.as_slice() {
        ["find", project, out] => find::find(project, out),
        ["apply", places, project, choice @ ..] => apply::apply(places, project, choice),
        [rustc, ..] if rustc.ends_with("rustc") => return find::wrap(args[1..].to_vec()),
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
