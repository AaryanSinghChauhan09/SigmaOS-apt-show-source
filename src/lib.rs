//! SigmaOS-apt-show-source — Debian Sources-index parser & lookup.
//!
//! SigmaOS-native component's `apt-show-source`: parses the `Sources` index
//! (source-package records: `Package`, `Version`, `Directory`, `Files` with
//! per-file checksums, `Homepage`, maintainer fields) and answers "show me
//! the source for package X" queries.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::collections::BTreeMap;

/// Errors raised by this component.
#[derive(Debug, thiserror::Error)]
pub enum ComponentError {
    /// A stanza was missing its `Package` field.
    #[error("stanza missing Package field")]
    MissingPackage,
}

/// Result alias for component operations.
pub type ComponentResult<T> = Result<T, ComponentError>;

/// One source file entry inside a `Files:`/`Checksums-*:` block.
///
/// Real Sources-index records use Debian Policy §5.5.1 multiline fields:
/// `Files:` carries `<md5sum> <size> <filename>` and
/// `Checksums-Sha1:`/`Checksums-Sha256:`/`Checksums-Sha512:` carry the same
/// `<hash> <size> <filename>` triple for the stronger algorithms.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceFile {
    /// Filename (e.g. `bash_5.2.orig.tar.xz`).
    pub name: String,
    /// Size in bytes.
    pub size: u64,
    /// MD5 hex digest.
    pub md5: String,
    /// SHA1 hex digest.
    pub sha1: String,
    /// SHA256 hex digest.
    pub sha256: String,
    /// SHA512 hex digest.
    pub sha512: String,
}

/// One parsed `Sources` stanza.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourcePkg {
    /// Source package name.
    pub package: String,
    /// Version.
    pub version: String,
    /// Pool directory (e.g. `pool/main/b/bash`).
    pub directory: String,
    /// Homepage URL.
    pub homepage: String,
    /// Maintainer field.
    pub maintainer: String,
    /// Binary packages built from this source.
    pub binaries: Vec<String>,
    /// Source files with checksums.
    pub files: Vec<SourceFile>,
}

impl SourcePkg {
    /// Download URLs for each source file given a mirror base URI —
    /// `<base>/<Directory>/<filename>`, how `apt-get source` fetches them.
    pub fn file_urls(&self, base: &str) -> Vec<String> {
        let base = base.trim_end_matches('/');
        let dir = self.directory.trim_matches('/');
        self.files
            .iter()
            .map(|f| format!("{}/{}/{}", base, dir, f.name))
            .collect()
    }

    /// The `.dsc` control-file URL for this source version. Pool filenames
    /// percent-encode `:` in versions as `%3a`.
    pub fn dsc_url(&self, base: &str) -> Option<String> {
        if self.package.is_empty() || self.version.is_empty() {
            return None;
        }
        let ver = self.version.replace(':', "%3a");
        Some(format!(
            "{}/{}/{}_{}.dsc",
            base.trim_end_matches('/'),
            self.directory.trim_matches('/'),
            self.package,
            ver
        ))
    }
}

/// Parsed `Sources` index.
#[derive(Debug, Default)]
pub struct SourcesIndex {
    by_name: BTreeMap<String, Vec<SourcePkg>>,
}

impl SourcesIndex {
    /// Empty index.
    pub fn new() -> Self {
        Self::default()
    }

    /// Parse `Sources` text. Stanzas separated by blank lines; `Key: value`
    /// fields; `Files:`/`Checksums-Sha*:`/`Binaries:` are continuation
    /// lists. File lines are `<hash> <size> <filename>` triples; entries
    /// for the same filename across the checksum fields are merged.
    pub fn parse(input: &str) -> ComponentResult<Self> {
        let mut idx = SourcesIndex::new();
        let mut cur = SourcePkg::default();
        let mut section = String::new(); // "", "files", "sha1", "sha256", "sha512", "binaries"
                                         // filename → entry, merged across Files/Checksums-* fields.
        let mut files_map: BTreeMap<String, SourceFile> = BTreeMap::new();

        macro_rules! flush {
            () => {
                if !cur.package.is_empty() {
                    cur.files = files_map.values().cloned().collect();
                    files_map.clear();
                    idx.by_name
                        .entry(cur.package.clone())
                        .or_default()
                        .push(std::mem::take(&mut cur));
                } else {
                    files_map.clear();
                }
                section.clear();
            };
        }

        for raw in input.lines() {
            let line = raw.trim_end();
            if line.trim().is_empty() {
                flush!();
                continue;
            }
            if line.starts_with(' ') || line.starts_with('\t') {
                let t = line.trim();
                match section.as_str() {
                    "files" | "sha1" | "sha256" | "sha512" => {
                        // <hash> <size> <filename>
                        let toks: Vec<&str> = t.split_whitespace().collect();
                        if toks.len() == 3 {
                            if let Ok(size) = toks[1].parse::<u64>() {
                                let e = files_map.entry(toks[2].to_string()).or_insert_with(|| {
                                    SourceFile {
                                        name: toks[2].to_string(),
                                        ..SourceFile::default()
                                    }
                                });
                                e.size = size;
                                match section.as_str() {
                                    "files" => e.md5 = toks[0].to_string(),
                                    "sha1" => e.sha1 = toks[0].to_string(),
                                    "sha256" => e.sha256 = toks[0].to_string(),
                                    _ => e.sha512 = toks[0].to_string(),
                                }
                            }
                        }
                    }
                    "binaries" => {
                        cur.binaries
                            .extend(t.split_whitespace().map(|s| s.to_string()));
                    }
                    _ => {}
                }
                continue;
            }
            // New field.
            let Some((key, val)) = line.split_once(':') else {
                continue;
            };
            let key = key.trim();
            let val = val.trim();
            match key {
                "Package" => {
                    flush!();
                    cur.package = val.to_string();
                }
                "Version" => {
                    cur.version = val.to_string();
                }
                "Directory" => {
                    cur.directory = val.to_string();
                }
                "Homepage" => {
                    cur.homepage = val.to_string();
                }
                "Maintainer" => {
                    cur.maintainer = val.to_string();
                }
                "Files" => {
                    section = "files".into();
                }
                "Checksums-Sha1" => {
                    section = "sha1".into();
                }
                "Checksums-Sha256" => {
                    section = "sha256".into();
                }
                "Checksums-Sha512" => {
                    section = "sha512".into();
                }
                "Binaries" => {
                    cur.binaries
                        .extend(val.split_whitespace().map(|x| x.to_string()));
                    section = "binaries".into();
                }
                _ => {
                    section.clear();
                }
            }
        }
        flush!();
        Ok(idx)
    }

    /// All versions of source package `name`.
    pub fn get(&self, name: &str) -> &[SourcePkg] {
        self.by_name.get(name).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Find the source package that builds binary `bin`.
    pub fn source_of_binary(&self, bin: &str) -> Option<&SourcePkg> {
        self.by_name
            .values()
            .flatten()
            .find(|s| s.binaries.iter().any(|b| b == bin))
    }

    /// All source package names (sorted).
    pub fn names(&self) -> Vec<&str> {
        self.by_name.keys().map(String::as_str).collect()
    }

    /// Number of source packages.
    pub fn len(&self) -> usize {
        self.by_name.values().map(Vec::len).sum()
    }

    /// Whether empty.
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "Package: bash\nVersion: 5.2.15-2\nDirectory: pool/main/b/bash\nHomepage: https://www.gnu.org/software/bash/\nMaintainer: Chet <chet@gnu.org>\nBinaries: bash bash-static bash-doc\nFiles:\n d41d8cd98f00b204e9800998ecf8427e 12345 bash_5.2.15.orig.tar.gz\n 5d41402abc4b2a76b9719d911017c592 999 bash_5.2.15-2.debian.tar.xz\nChecksums-Sha256:\n e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 12345 bash_5.2.15.orig.tar.gz\n 2c624232cdd221771294dfbb310aca000a0df6ac8b66b696d90ef06fdefb64a3 999 bash_5.2.15-2.debian.tar.xz\n\nPackage: zlib\nVersion: 1.2.13.dfsg-1\nDirectory: pool/main/z/zlib\nBinaries: zlib1g\n";

    #[test]
    fn parses_source_stanzas() {
        let idx = SourcesIndex::parse(SRC).unwrap();
        assert_eq!(idx.len(), 2);
        let b = &idx.get("bash")[0];
        assert_eq!(b.version, "5.2.15-2");
        assert_eq!(b.directory, "pool/main/b/bash");
        assert_eq!(b.binaries, vec!["bash", "bash-static", "bash-doc"]);
    }

    #[test]
    fn parses_files_with_checksums() {
        let idx = SourcesIndex::parse(SRC).unwrap();
        let b = &idx.get("bash")[0];
        assert_eq!(b.files.len(), 2);
        let f = &b.files[0];
        assert_eq!(f.name, "bash_5.2.15-2.debian.tar.xz");
        assert_eq!(f.size, 999);
        assert_eq!(f.md5, "5d41402abc4b2a76b9719d911017c592");
        // sha256 merged from Checksums-Sha256 by filename
        assert_eq!(
            f.sha256,
            "2c624232cdd221771294dfbb310aca000a0df6ac8b66b696d90ef06fdefb64a3"
        );
        let orig = b.files.iter().find(|x| x.name.contains("orig")).unwrap();
        assert_eq!(orig.sha256.len(), 64);
        assert!(orig.sha1.is_empty());
    }

    #[test]
    fn source_of_binary_lookup() {
        let idx = SourcesIndex::parse(SRC).unwrap();
        assert_eq!(idx.source_of_binary("bash").unwrap().package, "bash");
        assert_eq!(idx.source_of_binary("zlib1g").unwrap().package, "zlib");
        assert!(idx.source_of_binary("nonexistent").is_none());
    }

    #[test]
    fn names_sorted() {
        let idx = SourcesIndex::parse(SRC).unwrap();
        assert_eq!(idx.names(), vec!["bash", "zlib"]);
    }

    #[test]
    fn empty_ok() {
        assert!(SourcesIndex::parse("").unwrap().is_empty());
    }

    #[test]
    fn pool_urls() {
        let idx = SourcesIndex::parse(SRC).unwrap();
        let b = &idx.get("bash")[0];
        let urls = b.file_urls("https://deb.debian.org/debian");
        assert_eq!(urls.len(), 2);
        assert!(urls[0].starts_with("https://deb.debian.org/debian/pool/main/b/bash/bash_"));
        assert_eq!(
            b.dsc_url("https://deb.debian.org/debian").unwrap(),
            "https://deb.debian.org/debian/pool/main/b/bash/bash_5.2.15-2.dsc"
        );
    }
}
