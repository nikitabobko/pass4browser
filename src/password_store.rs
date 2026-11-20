use crate::Result;
use crate::secret::Secret;
use std::cmp::Reverse;
use std::collections::HashSet;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::{fs, io};

/// The entries, the most relevant to `hostname` first
pub fn list(store: &Path, hostname: &str) -> Result<Vec<String>> {
    let mut entries = Vec::new();
    walk(store, "", &mut entries, &mut HashSet::new())?;
    entries.sort_by_cached_key(|entry| (Reverse(relevance(entry, hostname)), entry.clone()));
    Ok(entries)
}

/// The suffix of `hostname` that the first of `entries` matches, or the whole `hostname` if it
/// matches none, without the `www.` prefix.
pub fn domain(entries: &[String], hostname: &str) -> String {
    let labels = entries
        .first()
        .map_or(0, |entry| relevance(entry, hostname));
    let domain = if labels == 0 {
        hostname.to_string()
    } else {
        let all: Vec<&str> = hostname.split('.').collect();
        all[all.len() - labels..].join(".")
    };
    match domain.strip_prefix("www.") {
        Some(rest) => rest.to_string(),
        None => domain,
    }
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
        if name.starts_with('.') {
            continue;
        }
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

fn entry_file(store: &Path, entry: &str) -> Result<PathBuf> {
    if entry.is_empty()
        || !Path::new(entry)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
    {
        return Err(format!("invalid entry: {entry}").into());
    }
    Ok(store.join(format!("{entry}.gpg")))
}

pub fn decrypt(gpg: &Path, store: &Path, entry: &str) -> Result<Secret> {
    let file = entry_file(store, entry)?;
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
    Ok(Secret::new(
        String::from_utf8_lossy(&output.stdout).into_owned(),
    ))
}

/// Encrypts `plaintext` into `entry`, and removes `old_entry` if it's a different one.
/// `old_entry` is `None` for a new entry.
pub fn save(
    gpg: &Path,
    store: &Path,
    old_entry: Option<&str>,
    entry: &str,
    plaintext: &Secret,
) -> Result {
    let old_file = old_entry
        .filter(|old_entry| *old_entry != entry)
        .map(|old_entry| entry_file(store, old_entry))
        .transpose()?;
    let file = entry_file(store, entry)?;
    if old_entry != Some(entry) && file.exists() {
        return Err(format!("{entry} already exists").into());
    }
    let recipients = recipients(store, entry)?;
    fs::create_dir_all(file.parent().unwrap())?;
    let encrypted = file.with_extension("gpg.tmp");
    let mut command = Command::new(gpg);
    command
        .args(["--encrypt", "--quiet", "--batch", "--yes"])
        .args(["--compress-algo=none", "--no-encrypt-to", "--output"])
        .arg(&encrypted);
    for recipient in recipients {
        command.args(["--recipient", &recipient]);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(plaintext.expose_secret().as_bytes())?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        let _ = fs::remove_file(&encrypted);
        return Err(String::from_utf8_lossy(&output.stderr).trim().into());
    }
    fs::rename(encrypted, &file)?;
    if let Some(old_file) = old_file {
        fs::remove_file(&old_file)?;
        let mut dir = old_file.parent();
        while let Some(empty) = dir.filter(|dir| *dir != store && fs::remove_dir(dir).is_ok()) {
            dir = empty.parent();
        }
    }
    Ok(())
}

/// The recipients of the nearest `.gpg-id` above `entry`, like `pass` encrypts for
fn recipients(store: &Path, entry: &str) -> Result<Vec<String>> {
    let mut dir = Path::new(entry);
    while let Some(parent) = dir.parent() {
        let ids_file = store.join(parent).join(".gpg-id");
        if ids_file.is_file() {
            let ids: Vec<String> = fs::read_to_string(&ids_file)?
                .lines()
                .map(|line| {
                    line.split('#')
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .to_string()
                })
                .filter(|id| !id.is_empty())
                .collect();
            if ids.is_empty() {
                return Err(format!("{} lists no keys", ids_file.display()).into());
            }
            return Ok(ids);
        }
        dir = parent;
    }
    Err(format!("no .gpg-id in {}", store.display()).into())
}

/// Stages `files` of the store. `false` if the store isn't a git repository.
pub fn stage(git: Option<&Path>, store: &Path, files: &[&str]) -> Result<bool> {
    if !store.join(".git").exists() {
        return Ok(false);
    }
    let git = git.ok_or("the password store is a git repository, but git is not found")?;
    let output = git_in(git, store)
        .args(["add", "--all", "--"])
        .args(files)
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().into());
    }
    Ok(true)
}

pub fn commit(git: &Path, store: &Path, files: &[&str], message: &str) -> io::Result<Output> {
    git_in(git, store)
        .args(["commit", "--message", message, "--"])
        .args(files)
        .output()
}

fn git_in(git: &Path, store: &Path) -> Command {
    let mut command = Command::new(git);
    command.arg("-C").arg(store);
    command
}

#[cfg(test)]
mod tests {
    use super::{domain, relevance};

    #[test]
    fn domain_of_hostnames() {
        let domain = |first: &str, hostname| domain(&[first.into()], hostname);
        assert_eq!(domain("example.org/john", "a.example.org"), "example.org");
        assert_eq!(domain("a.example.org", "a.example.org"), "a.example.org");
        assert_eq!(domain("other.org", "a.example.org"), "a.example.org");
        assert_eq!(domain("john", ""), "");
        assert_eq!(domain("john", "www.example.org"), "example.org");
        assert_eq!(domain("www.example.org", "www.example.org"), "example.org");
        assert_eq!(domain("example.org", "www.example.org"), "example.org");
        assert_eq!(super::domain(&[], "a.example.org"), "a.example.org");
    }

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
