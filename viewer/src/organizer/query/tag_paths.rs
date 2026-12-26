// SPDX-License-Identifier: AGPL-3.0-only
use super::{BTreeMap, Counts};
use std::ops::Bound::{Included, Unbounded};

/// One level of the live tag list. The path borrows the original spelling.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TagPath<'a> {
    pub path: &'a str,
    /// Live assets tagged with this exact spelling, absent for a virtual parent.
    pub exact: Option<usize>,
    /// Distinct tags strictly below this path at any depth, not an asset count.
    pub descendants: usize,
}

// Recognize URI schemes even without "//" (e.g. data:image/png, file:/tmp).
// Dotted names such as UI.v2 can still be used as path segments.
fn address(root: &str) -> bool {
    if root
        .as_bytes()
        .get(..4)
        .is_some_and(|s| s.eq_ignore_ascii_case(b"www."))
    {
        return true;
    }
    let Some((scheme, _)) = root.split_once(':') else {
        return false;
    };
    let mut bytes = scheme.bytes();
    bytes.next().is_some_and(|c| c.is_ascii_alphabetic())
        && bytes.all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.'))
}

fn valid(tag: &str) -> bool {
    let mut parts = tag.split('/');
    let root = parts.next().unwrap_or_default().trim();
    !root.is_empty() && !address(root) && parts.all(|p| !p.trim().is_empty())
}

impl TagPath<'_> {
    /// Literal labels, including malformed paths and URLs, have no parent.
    pub fn parent(tag: &str) -> Option<&str> {
        let (parent, _) = tag.rsplit_once('/')?;
        valid(tag).then_some(parent)
    }
}

pub(super) fn matches(path: &str, tag: &str) -> bool {
    tag.strip_prefix(path)
        .is_some_and(|tail| tail.is_empty() || tail.starts_with('/') && valid(tag))
}

impl Counts {
    pub fn has_tag_paths(&self) -> bool {
        self.tags.keys().any(|tag| TagPath::parent(tag).is_some())
    }

    /// Group one level only. Keys like a/a! can sort between a/a and a/a/b,
    /// so coalescing adjacent rows would split a real tag from its descendants.
    pub fn tag_paths(&self, parent: &str) -> Vec<TagPath<'_>> {
        let prefix = if parent.is_empty() {
            String::new()
        } else {
            format!("{parent}/")
        };
        let mut level: BTreeMap<&str, (Option<usize>, usize)> = BTreeMap::new();
        for (tag, &count) in self
            .tags
            .range::<str, _>((Included(prefix.as_str()), Unbounded))
        {
            let Some(rest) = tag.strip_prefix(prefix.as_str()) else {
                break;
            };
            if !valid(tag) {
                if parent.is_empty() {
                    level.entry(tag).or_default().0 = Some(count);
                }
            } else if let Some((head, _)) = rest.split_once('/') {
                let path = &tag[..prefix.len() + head.len()];
                level.entry(path).or_default().1 += 1;
            } else {
                level.entry(tag).or_default().0 = Some(count);
            }
        }
        level
            .into_iter()
            .map(|(path, (exact, descendants))| TagPath {
                path,
                exact,
                descendants,
            })
            .collect()
    }
}
