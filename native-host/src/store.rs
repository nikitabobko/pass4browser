use crate::Result;
use std::cmp::Reverse;
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::{fs, io};

pub fn list(store: &Path, hostname: &str) -> Result<(Vec<String>, usize)> {
    let mut entries = Vec::new();
    walk(store, "", &mut entries, &mut HashSet::new())?;
    entries.sort_by_cached_key(|entry| (Reverse(relevance(entry, hostname)), entry.clone()));
    let matched = entries
        .iter()
        .take_while(|entry| relevance(entry, hostname) > 0)
        .count();
    Ok((entries, matched))
}

fn walk(
    dir: &Path,
    prefix: &str,
    entries: &mut Vec<String>,
    visited: &mut HashSet<PathBuf>,
) -> io::Result<()> {
    // Symlinked directories are followed, like `pass` does, so guard against symlink loops
    if !visited.insert(fs::canonicalize(dir)?) {
        return Ok(());
    }
    for dir_entry in fs::read_dir(dir)? {
        let dir_entry = dir_entry?;
        let Ok(name) = dir_entry.file_name().into_string() else {
            continue;
        };
        if dir_entry.path().is_dir() {
            walk(
                &dir_entry.path(),
                &format!("{prefix}{name}/"),
                entries,
                visited,
            )?;
        } else if let Some(entry) = name.strip_suffix(".gpg") {
            entries.push(format!("{prefix}{entry}"));
        }
    }
    Ok(())
}

/// The number of labels in the longest suffix of `hostname` that is a path component of `entry`.
/// Single-label suffixes like `org` don't count, unless the whole hostname is single-label.
fn relevance(entry: &str, hostname: &str) -> usize {
    let labels: Vec<&str> = hostname.split('.').collect();
    (0..labels.len())
        .filter(|skipped| *skipped == 0 || labels.len() - skipped >= 2)
        .find(|skipped| {
            entry
                .split('/')
                .any(|component| component.eq_ignore_ascii_case(&labels[*skipped..].join(".")))
        })
        .map_or(0, |skipped| labels.len() - skipped)
}

pub fn decrypt(gpg: &Path, store: &Path, entry: &str) -> Result<String> {
    if entry.is_empty()
        || !Path::new(entry)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
    {
        return Err(format!("invalid entry: {entry}").into());
    }
    let file = store.join(format!("{entry}.gpg"));
    if !file.is_file() {
        return Err(format!("no such entry: {entry}").into());
    }
    let output = Command::new(gpg)
        .args(["--decrypt", "--quiet", "--batch", "--yes"])
        .arg(file)
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::relevance;

    #[test]
    fn relevance_of_entries() {
        assert_eq!(
            relevance("work/example.org/john", "accounts.example.org"),
            2
        );
        assert_eq!(relevance("accounts.example.org", "accounts.example.org"), 3);
        assert_eq!(relevance("Example.org", "example.org"), 2);
        assert_eq!(relevance("www.example.org", "example.org"), 0);
        assert_eq!(relevance("org/john", "example.org"), 0);
        assert_eq!(relevance("localhost/john", "localhost"), 1);
        assert_eq!(relevance("work/example.org/john", ""), 0);
    }
}
