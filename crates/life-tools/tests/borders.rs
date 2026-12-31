use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

const OWN_PARTS: [&str; 2] = ["life-core", "life-tools"];
const OF_A_COMPUTER_OR_A_NETWORK: [&str; 17] = [
    "anthropic",
    "async-std",
    "hyper",
    "iroh",
    "keyring",
    "mio",
    "nix",
    "opentui",
    "quinn",
    "reqwest",
    "rustix",
    "rustls",
    "smol",
    "socket2",
    "tempfile",
    "tokio",
    "ureq",
];
const NOT_FOR_THE_TOOLS: [&str; 7] =
    ["std::env", "std::net", "std::os", "std::process", "std::thread", "env::", "extern crate"];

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
    let foreign: Vec<&str> =
        OF_A_COMPUTER_OR_A_NETWORK.into_iter().filter(|name| packages.contains(*name)).collect();
    assert!(foreign.is_empty(), "{foreign:?}");
}

#[test]
fn the_tools_open_no_socket_start_no_program_and_read_no_environment() {
    let sources: Vec<PathBuf> =
        folder().join("src").read_dir().unwrap().map(|entry| entry.unwrap().path()).collect();
    assert!(sources.iter().any(|path| path.ends_with("tools.rs")), "{sources:?}");
    for path in sources {
        let source = std::fs::read_to_string(&path).unwrap();
        for word in NOT_FOR_THE_TOOLS {
            assert!(!source.contains(word), "{} has {word}", path.display());
        }
    }
}
