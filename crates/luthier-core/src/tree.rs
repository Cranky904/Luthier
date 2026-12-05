//! The folder/file tree shown in the sidebar.

use crate::{Manifest, RelPath, natural};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileKind {
    Markdown,
    Purfle,
    Text,
}

impl FileKind {
    pub fn from_name(name: &str) -> Option<Self> {
        let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
        match ext.as_str() {
            "md" | "markdown" => Some(Self::Markdown),
            "purf" => Some(Self::Purfle),
            "txt" => Some(Self::Text),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeKind {
    Folder(Vec<Node>),
    File(FileKind),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    pub path: RelPath,
    pub kind: NodeKind,
}

impl Node {
    pub fn is_folder(&self) -> bool {
        matches!(self.kind, NodeKind::Folder(_))
    }

    pub fn children(&self) -> &[Node] {
        match &self.kind {
            NodeKind::Folder(children) => children,
            NodeKind::File(_) => &[],
        }
    }

    /// Display name: files lose their extension.
    pub fn title(&self) -> &str {
        match self.kind {
            NodeKind::File(_) => self.name.rsplit_once('.').map_or(&self.name, |(s, _)| s),
            NodeKind::Folder(_) => &self.name,
        }
    }

    /// All files in this subtree, depth-first in display order.
    pub fn files(&self) -> Vec<&Node> {
        let mut out = Vec::new();
        collect_files(std::slice::from_ref(self), &mut out);
        out
    }
}

pub fn collect_files<'a>(nodes: &'a [Node], out: &mut Vec<&'a Node>) {
    for node in nodes {
        match &node.kind {
            NodeKind::File(_) => out.push(node),
            NodeKind::Folder(children) => collect_files(children, out),
        }
    }
}

pub fn find<'a>(nodes: &'a [Node], path: &str) -> Option<&'a Node> {
    for node in nodes {
        if node.path == path {
            return Some(node);
        }
        if path.starts_with(&node.path)
            && path[node.path.len()..].starts_with('/')
            && let Some(found) = find(node.children(), path)
        {
            return Some(found);
        }
    }
    None
}

/// Scans `dir` (relative path `rel`) into ordered nodes. Hidden entries,
/// `luthier.toml` and files with unknown extensions are skipped.
pub fn scan(root: &Path, rel: &str, manifest: &Manifest) -> Vec<Node> {
    let dir = if rel.is_empty() {
        root.to_path_buf()
    } else {
        root.join(rel)
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };

    let mut nodes: Vec<Node> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            if name.starts_with('.') || (rel.is_empty() && name == crate::manifest::FILE_NAME) {
                return None;
            }
            let path = crate::join(rel, &name);
            let file_type = entry.file_type().ok()?;
            let kind = if file_type.is_dir() {
                NodeKind::Folder(scan(root, &path, manifest))
            } else {
                NodeKind::File(FileKind::from_name(&name)?)
            };
            Some(Node { name, path, kind })
        })
        .collect();

    let order = manifest.order.get(rel);
    let rank = |name: &str| {
        order
            .and_then(|o| o.iter().position(|n| n == name))
            .unwrap_or(usize::MAX)
    };
    nodes.sort_by(|a, b| {
        rank(&a.name)
            .cmp(&rank(&b.name))
            .then_with(|| natural::compare(&a.name, &b.name))
    });
    nodes
}
