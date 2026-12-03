//! Guard for the Creusot contracts (`cala-ledger-kernel/VERIFICATION.md`): a contract is
//! only worth something if Creusot proves it. `#[trusted]` makes Creusot
//! assume a contract instead, so this test rejects any `ensures` or `requires`
//! on a trusted item or inside a trusted module. Trusted code without a
//! contract is fine: nothing is assumed about it.
//!
//! The scan is textual, so it runs in the ordinary test suite with no Creusot
//! toolchain.

use std::{
    fs,
    path::{Path, PathBuf},
};

const CONTRACT: [&str; 2] = ["ensures(", "requires("];

fn has_contract(text: &str) -> bool {
    CONTRACT.iter().any(|clause| text.contains(clause))
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// The name declared by `mod name;`, with any visibility.
fn declared_module(line: &str) -> Option<&str> {
    let line = line.trim().strip_suffix(';')?;
    let (visibility, name) = line.rsplit_once("mod ")?;
    let visibility = visibility.trim();
    (visibility.is_empty() || visibility.starts_with("pub")).then_some(name.trim())
}

/// The file a `mod name;` in `parent` refers to.
fn module_file(parent: &Path, name: &str) -> Option<PathBuf> {
    let dir = parent.parent()?;
    let own_dir = match parent.file_stem()?.to_str()? {
        "lib" | "main" | "mod" => dir.to_path_buf(),
        stem => dir.join(stem),
    };
    [
        own_dir.join(format!("{name}.rs")),
        own_dir.join(name).join("mod.rs"),
    ]
    .into_iter()
    .find(|candidate| candidate.is_file())
}

/// Every violation in one file: a trusted item that carries a contract, or a
/// trusted `mod name;` whose file holds one.
fn violations(path: &Path, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    // The attributes of the item being read, and the bracket depth inside an
    // attribute that spans several lines.
    let mut attributes = String::new();
    let mut depth = 0i32;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        let in_attribute = depth > 0 || trimmed.starts_with("#[");
        if in_attribute {
            attributes.push_str(trimmed);
            attributes.push('\n');
            for c in trimmed.chars() {
                match c {
                    '[' | '(' | '{' => depth += 1,
                    ']' | ')' | '}' => depth -= 1,
                    _ => {}
                }
            }
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        // `trimmed` is the item the attributes belong to.
        let attrs = std::mem::take(&mut attributes);
        if !attrs.contains("trusted") {
            continue;
        }
        let at = format!("{}:{}", path.display(), index + 1);
        if has_contract(&attrs) {
            found.push(format!("{at}: `#[trusted]` on an item with a contract"));
        }
        if let Some(name) = declared_module(trimmed) {
            match module_file(path, name) {
                Some(file) if has_contract(&fs::read_to_string(&file).unwrap()) => {
                    found.push(format!("{at}: trusted module `{name}` holds a contract"))
                }
                Some(_) => {}
                None => found.push(format!("{at}: cannot find the file of module `{name}`")),
            }
        } else if trimmed.contains("mod ") && trimmed.ends_with('{') {
            found.push(format!(
                "{at}: `#[trusted]` on an inline module; give it its own file so this guard \
                 can check it"
            ));
        }
    }
    found
}

#[test]
fn no_trusted_item_carries_a_contract() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_files(&root.join("src"), &mut files);
    assert!(files.len() >= 2, "the scan found too few files");

    let found: Vec<String> = files
        .iter()
        .flat_map(|path| violations(path, &fs::read_to_string(path).unwrap()))
        .collect();
    assert!(
        found.is_empty(),
        "a `#[trusted]` contract is assumed, not proved; prove it or remove it \
         (cala-ledger-kernel/VERIFICATION.md):\n{}",
        found.join("\n")
    );
}

#[test]
fn the_scan_sees_a_trusted_contract() {
    let on_item = "\
#[cfg_attr(creusot, ensures(match result {
    Ok(_) => true,
    Err(_) => false,
}))]
#[cfg_attr(creusot, trusted)]
fn f() {}
";
    assert_eq!(violations(Path::new("x.rs"), on_item).len(), 1);

    let without_contract = "\
#[cfg_attr(creusot, trusted)]
fn f() {}

#[cfg_attr(creusot, ensures(true))]
fn g() {}
";
    assert!(violations(Path::new("x.rs"), without_contract).is_empty());

    // A trusted module whose file holds a contract must be reported.
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("creusot_trust_fixture");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("with_contract.rs"),
        "#[cfg_attr(creusot, ensures(true))]\nfn f() {}\n",
    )
    .unwrap();
    fs::write(dir.join("without_contract.rs"), "fn f() {}\n").unwrap();
    let lib = dir.join("lib.rs");
    let trusted_module = "#[cfg_attr(creusot, trusted)]\nmod with_contract;\n";
    assert_eq!(violations(&lib, trusted_module).len(), 1);
    let clean_module = "#[cfg_attr(creusot, trusted)]\nmod without_contract;\n";
    assert!(violations(&lib, clean_module).is_empty());
}
