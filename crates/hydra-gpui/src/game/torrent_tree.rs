//! The torrent step's file tree: folders from the paths, totals, sorting by
//! name or size, search and the visible rows.

use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub index: i64,
    pub path: String,
    pub length: u64,
}

/// A folder (index 0 is the root).
#[derive(Clone, Debug, Default)]
struct Folder {
    name: String,
    children: Vec<usize>,
    direct: Vec<i64>,
    all: Vec<i64>,
    total: u64,
}

/// The folders built from the files' paths.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    folders: Vec<Folder>,
    names: HashMap<i64, String>,
    files: HashMap<i64, File>,
}

impl Tree {
    pub fn build(files: &[File]) -> Tree {
        let mut tree = Tree {
            folders: vec![Folder::default()],
            names: HashMap::new(),
            files: files.iter().map(|f| (f.index, f.clone())).collect(),
        };
        let mut by_path: HashMap<String, usize> = HashMap::new();
        for file in files {
            let normalized = file.path.replace('\\', "/");
            let parts: Vec<&str> = normalized.split('/').filter(|p| !p.is_empty()).collect();
            let name = parts.last().map_or(file.path.clone(), |n| n.to_string());
            tree.names.insert(file.index, name);
            if parts.len() <= 1 {
                tree.folders[0].direct.push(file.index);
                continue;
            }
            let mut parent = 0;
            let mut path = String::new();
            for segment in &parts[..parts.len() - 1] {
                if !path.is_empty() {
                    path.push('/');
                }
                path.push_str(segment);
                let id = match by_path.get(&path) {
                    Some(id) => *id,
                    None => {
                        let id = tree.folders.len();
                        tree.folders.push(Folder {
                            name: segment.to_string(),
                            ..Folder::default()
                        });
                        tree.folders[parent].children.push(id);
                        by_path.insert(path.clone(), id);
                        id
                    }
                };
                parent = id;
            }
            tree.folders[parent].direct.push(file.index);
        }
        tree.compute(0);
        tree
    }

    /// A folder's files, its subfolders' included, and their total size.
    fn compute(&mut self, id: usize) -> Vec<i64> {
        let children = self.folders[id].children.clone();
        let mut all = self.folders[id].direct.clone();
        for child in children {
            all.extend(self.compute(child));
        }
        self.folders[id].total = all
            .iter()
            .map(|i| self.files.get(i).map_or(0, |f| f.length))
            .sum();
        self.folders[id].all = all.clone();
        all
    }

    pub fn root_folders(&self) -> Vec<usize> {
        self.folders
            .first()
            .map(|root| root.children.clone())
            .unwrap_or_default()
    }

    pub fn folder_files(&self, id: usize) -> &[i64] {
        self.folders.get(id).map_or(&[], |f| &f.all)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Name,
    Size,
}

/// A visible row of the tree.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Folder {
        id: usize,
        depth: usize,
        name: String,
        total: u64,
        selected: usize,
        count: usize,
        expanded: bool,
    },
    File {
        index: i64,
        depth: usize,
        name: String,
        length: u64,
        selected: bool,
    },
}

/// A locale-like order for file names: case-insensitive first.
fn compare_names(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then(a.cmp(b))
}

/// The visible rows (search expands every folder).
pub fn rows(
    tree: &Tree,
    selected: &HashSet<i64>,
    expanded: &HashSet<usize>,
    search: &str,
    sort: Sort,
) -> Vec<Row> {
    if tree.folders.is_empty() {
        return Vec::new();
    }
    let query = search.trim().to_lowercase();
    let matching = tree
        .files
        .values()
        .filter(|f| query.is_empty() || f.path.to_lowercase().contains(&query))
        .map(|f| f.index)
        .collect();
    let mut walk = Walk {
        tree,
        selected,
        expanded,
        query,
        sort,
        matching,
        memo: HashMap::new(),
        out: Vec::new(),
    };
    let mut roots = tree.folders[0].children.clone();
    roots.sort_by(|a, b| walk.compare_folders(*a, *b));
    for root in roots {
        walk.folder(root, 0);
    }
    let mut files = walk.visible_files(0);
    files.sort_by(|a, b| walk.compare_files(*a, *b));
    for index in files {
        walk.file(index, 0);
    }
    walk.out
}

struct Walk<'a> {
    tree: &'a Tree,
    selected: &'a HashSet<i64>,
    expanded: &'a HashSet<usize>,
    query: String,
    sort: Sort,
    matching: HashSet<i64>,
    memo: HashMap<usize, bool>,
    out: Vec<Row>,
}

impl Walk<'_> {
    /// The folder or something in it matches the search.
    fn has_match(&mut self, id: usize) -> bool {
        if self.query.is_empty() {
            return true;
        }
        if let Some(found) = self.memo.get(&id) {
            return *found;
        }
        let folder = &self.tree.folders[id];
        let mut found = folder.name.to_lowercase().contains(&self.query)
            || folder.direct.iter().any(|i| self.matching.contains(i));
        if !found {
            for child in folder.children.clone() {
                if self.has_match(child) {
                    found = true;
                    break;
                }
            }
        }
        self.memo.insert(id, found);
        found
    }

    fn compare_files(&self, a: i64, b: i64) -> std::cmp::Ordering {
        match self.sort {
            Sort::Name => compare_names(
                self.tree.names.get(&a).map_or("", String::as_str),
                self.tree.names.get(&b).map_or("", String::as_str),
            ),
            Sort::Size => {
                let size = |i: i64| self.tree.files.get(&i).map_or(0, |f| f.length);
                size(a).cmp(&size(b))
            }
        }
    }

    fn compare_folders(&self, a: usize, b: usize) -> std::cmp::Ordering {
        let folders = &self.tree.folders;
        match self.sort {
            Sort::Name => compare_names(&folders[a].name, &folders[b].name),
            Sort::Size => folders[a].total.cmp(&folders[b].total),
        }
    }

    fn visible_files(&self, id: usize) -> Vec<i64> {
        self.tree.folders[id]
            .direct
            .iter()
            .copied()
            .filter(|i| self.query.is_empty() || self.matching.contains(i))
            .collect()
    }

    fn file(&mut self, index: i64, depth: usize) {
        let Some(file) = self.tree.files.get(&index) else {
            return;
        };
        self.out.push(Row::File {
            index,
            depth,
            name: self
                .tree
                .names
                .get(&index)
                .cloned()
                .unwrap_or(file.path.clone()),
            length: file.length,
            selected: self.selected.contains(&index),
        });
    }

    /// The folder's rows: the folder, its sorted child folders, its sorted
    /// files.
    fn folder(&mut self, id: usize, depth: usize) {
        if !self.has_match(id) {
            return;
        }
        let tree = self.tree;
        let folder = &tree.folders[id];
        let selected = folder
            .all
            .iter()
            .filter(|i| self.selected.contains(i))
            .count();
        let open = !self.query.is_empty() || self.expanded.contains(&id);
        self.out.push(Row::Folder {
            id,
            depth,
            name: folder.name.clone(),
            total: folder.total,
            selected,
            count: folder.all.len(),
            expanded: open,
        });
        if !open {
            return;
        }
        let mut children = folder.children.clone();
        children.sort_by(|a, b| self.compare_folders(*a, *b));
        for child in children {
            self.folder(child, depth + 1);
        }
        let mut files = self.visible_files(id);
        files.sort_by(|a, b| self.compare_files(*a, *b));
        for index in files {
            self.file(index, depth + 1);
        }
    }
}

// ---- the step's state and UI
