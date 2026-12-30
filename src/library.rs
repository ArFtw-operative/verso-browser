use anyhow::{Result, ensure};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};
use tempfile::NamedTempFile;
use url::Url;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub url: String,
    pub title: String,
    pub text: Option<String>,
}

pub fn web_url(input: &str) -> Result<Url> {
    ensure!(input.len() <= 4096, "Address too long");
    let u = Url::parse(input)?;
    ensure!(
        matches!(u.scheme(), "https" | "http")
            && u.host().is_some()
            && u.username().is_empty()
            && u.password().is_none(),
        "Enter an HTTP or HTTPS address without credentials"
    );
    Ok(u)
}

pub fn list(dir: &Path) -> Result<Vec<Entry>> {
    match fs::read(dir.join("library.json")) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

// Serialize concurrent MCP and window edits. Persist the complete replacement in the same directory.
pub fn edit(dir: &Path, url: &str, entry: Option<Entry>) -> Result<()> {
    fs::create_dir_all(dir)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("library.lock"))?;
    FileExt::lock_exclusive(&lock)?;
    let mut items = list(dir)?;
    let existing = items.iter().position(|e| e.url == url);
    match (entry, existing) {
        (Some(mut e), Some(i)) => {
            if e.text.is_none() {
                e.text = items[i].text.take();
            }
            items[i] = e;
        }
        (Some(e), None) => {
            ensure!(items.len() < 512, "Library is full");
            items.push(e);
        }
        (None, Some(i)) => {
            items.remove(i);
        }
        (None, None) => return Ok(()),
    }
    let mut tmp = NamedTempFile::new_in(dir)?;
    serde_json::to_writer(tmp.as_file_mut(), &items)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;
    tmp.persist(dir.join("library.json"))?;
    Ok(())
}

#[test]
fn bookmark_update_preserves_archive() {
    let t = tempfile::tempdir().unwrap();
    for text in [Some("offline".into()), None] {
        edit(
            t.path(),
            "https://example.org/",
            Some(Entry {
                url: "https://example.org/".into(),
                title: "Example".into(),
                text,
            }),
        )
        .unwrap();
    }
    let items = list(t.path()).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].text.as_deref(), Some("offline"));
    edit(t.path(), &items[0].url, None).unwrap();
    assert!(list(t.path()).unwrap().is_empty());
}
#[test]
fn reject_privileged_urls() {
    for u in [
        "file:///c:/",
        "javascript:alert(1)",
        "https://a:b@example.org",
    ] {
        assert!(web_url(u).is_err());
    }
}
