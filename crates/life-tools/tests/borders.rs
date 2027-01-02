use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

const OWN_PARTS: [&str; 2] = ["life-core", "life-tools"];
const FOREIGN_PARTS_ALLOWED: &str = "arrayvec autocfg block-buffer cfg-if const-oid cpufeatures crypto-common \
     digest equivalent foldhash hashbrown hybrid-array indexmap itoa jiff jiff-core jiff-static jiff-tzdb \
     jiff-tzdb-platform libc memchr num-traits portable-atomic portable-atomic-util proc-macro2 quote \
     rust_decimal serde serde_core serde_derive serde_json sha2 syn typenum unicode-ident windows-link zmij";
const NOT_FOR_THE_TOOLS: [&str; 8] =
    ["env::", "net::", "os::", "process::", "thread::", "extern crate", "from_environment", "notify_desktop"];

fn folder() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn everything_it_is_built_from() -> BTreeSet<String> {
    let tree = Command::new(env!("CARGO"))
        .args(["tree", "--package", "life-tools", "--edges", "normal,build", "--target", "all"])
        .args(["--prefix", "none", "--format", "{p}", "--offline", "--locked"])
        .current_dir(folder())
        .output()
        .unwrap();
    assert!(tree.status.success(), "{}", String::from_utf8_lossy(&tree.stderr));
    let tree = String::from_utf8(tree.stdout).unwrap();
    tree.lines().filter_map(|line| line.split(' ').next()).map(str::to_owned).collect()
}

#[test]
fn the_tools_are_built_without_a_network_a_terminal_or_a_runtime() {
    let packages = everything_it_is_built_from();
    let own: Vec<&String> = packages.iter().filter(|name| name.starts_with("life")).collect();
    assert_eq!(own, OWN_PARTS);
    let allowed: BTreeSet<&str> = FOREIGN_PARTS_ALLOWED.split_whitespace().collect();
    let foreign: Vec<&String> = packages
        .iter()
        .filter(|name| !name.starts_with("life") && !allowed.contains(name.as_str()))
        .collect();
    assert!(foreign.is_empty(), "{foreign:?}");
}

fn imported(before: &str, tree: &str, all: &mut Vec<String>) {
    let (mut depth, mut start) = (0, 0);
    let tree = tree.trim();
    let parts = tree.char_indices().filter_map(|(at, letter)| {
        match letter {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => return Some(&tree[std::mem::replace(&mut start, at + 1)..at]),
            _ => {}
        }
        None
    });
    let mut parts: Vec<&str> = parts.collect();
    parts.push(&tree[start..]);
    for part in parts.into_iter().map(str::trim).filter(|part| !part.is_empty()) {
        match part.split_once('{') {
            Some((path, inside)) => {
                imported(&format!("{before}{path}"), inside.trim_end().trim_end_matches('}'), all);
            }
            None => all.push(format!("{before}{}::", part.split(" as ").next().unwrap())),
        }
    }
}

fn with_every_import_written_out(source: &str) -> String {
    let mut all = Vec::new();
    for import in source.split("use ").skip(1).filter_map(|rest| rest.split(';').next()) {
        imported("", import, &mut all);
    }
    format!("{source}\n{}", all.join("\n"))
}

fn what_is_not_for_the_tools(source: &str) -> Vec<&'static str> {
    let source = with_every_import_written_out(source);
    NOT_FOR_THE_TOOLS.into_iter().filter(|word| source.contains(word)).collect()
}

#[test]
fn a_forbidden_part_is_seen_however_it_is_imported() {
    for source in [
        "use std::env;",
        "use std::{env, fs};",
        "use std::{fs, collections::{BTreeMap, BTreeSet}, process::Command};",
        "use std::{\n    fs,\n    net,\n};",
        "use std::thread as work;",
        "Location::from_environment()",
        "notify_desktop(title, text)",
    ] {
        assert!(!what_is_not_for_the_tools(source).is_empty(), "{source}");
    }
    assert!(what_is_not_for_the_tools("use std::{collections::BTreeMap, sync::Arc};").is_empty());
}

fn sources_in(folder: &Path) -> Vec<PathBuf> {
    let paths = folder.read_dir().unwrap().map(|entry| entry.unwrap().path());
    paths.flat_map(|path| if path.is_dir() { sources_in(&path) } else { vec![path] }).collect()
}

#[test]
fn the_tools_open_no_socket_start_no_program_and_read_no_environment() {
    let sources = sources_in(&folder().join("src"));
    assert!(sources.iter().any(|path| path.ends_with("errands/shelf.rs")), "{sources:?}");
    for path in sources {
        let found = what_is_not_for_the_tools(&std::fs::read_to_string(&path).unwrap());
        assert!(found.is_empty(), "{} has {found:?}", path.display());
    }
}
