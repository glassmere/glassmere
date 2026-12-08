//! Every relative link in the repository's Markdown names a file that exists,
//! and a `#fragment` names a heading that exists in it. Links to other sites
//! are not followed.
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Pushes the Markdown files of `dir`, and of its folders when `deep`.
fn markdown(dir: &Path, deep: bool, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if deep {
                markdown(&path, true, files);
            }
        } else if path.extension().is_some_and(|extension| extension == "md") {
            files.push(path);
        }
    }
}

/// The lines of `text` that are not in a code block.
fn prose(text: &str) -> impl Iterator<Item = &str> {
    let mut fenced = false;
    text.lines().filter(move |line| {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            return false;
        }
        !fenced
    })
}

/// The id a heading gets: lower case, spaces to hyphens, punctuation gone.
fn anchor(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter(|ch| ch.is_alphanumeric() || matches!(ch, '-' | '_' | ' '))
        .map(|ch| if ch == ' ' { '-' } else { ch })
        .collect()
}

fn anchors(file: &Path) -> HashSet<String> {
    let text = fs::read_to_string(file).unwrap();
    prose(&text)
        .filter(|line| line.starts_with('#'))
        .map(|line| anchor(line.trim_start_matches('#')))
        .collect()
}

#[test]
fn relative_links_and_their_fragments_resolve() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for (dir, deep) in [(".", false), ("docs", true), ("book/src", true)] {
        markdown(&root.join(dir), deep, &mut files);
    }
    for entry in fs::read_dir(root.join("crates")).unwrap().flatten() {
        files.push(entry.path().join("README.md"));
    }
    files.retain(|file| file.exists());
    assert!(files.len() > 40, "found only {} files", files.len());

    let mut broken = Vec::new();
    for file in &files {
        let text = fs::read_to_string(file).unwrap();
        for line in prose(&text) {
            for (at, _) in line.match_indices("](") {
                let link = line[at + 2..].split(')').next().unwrap_or_default();
                if link.is_empty()
                    || link.contains(char::is_whitespace)
                    || link.starts_with("http")
                    || link.starts_with("mailto:")
                {
                    continue;
                }
                let (path, fragment) = link.split_once('#').unwrap_or((link, ""));
                let target = if path.is_empty() {
                    file.clone()
                } else {
                    file.parent().unwrap().join(path)
                };
                let found = target.exists()
                    && (fragment.is_empty()
                        || target.extension().is_none_or(|extension| extension != "md")
                        || anchors(&target).contains(fragment));
                if !found {
                    let name = file.strip_prefix(&root).unwrap_or(file);
                    broken.push(format!("{}: {link}", name.display()));
                }
            }
        }
    }
    assert!(broken.is_empty(), "broken links:\n{}", broken.join("\n"));
}
