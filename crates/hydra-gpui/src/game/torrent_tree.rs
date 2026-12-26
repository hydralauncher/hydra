//! The torrent step's file tree: folders from the paths, totals, sorting by
//! name or size, search and the visible rows. Shared by the desktop's torrent
//! step and Big Picture's.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use gpui::SharedString;

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub index: i64,
    pub path: String,
    pub length: u64,
}

/// A folder (index 0 is the root).
#[derive(Clone, Debug, Default)]
struct Folder {
    name: SharedString,
    /// The folder around it.
    parent: usize,
    children: Vec<usize>,
    direct: Vec<i64>,
    all: Vec<i64>,
    total: u64,
}

/// The folders built from the files' paths.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    folders: Vec<Folder>,
    names: HashMap<i64, SharedString>,
    files: HashMap<i64, File>,
    /// The folder each file is in.
    folder_of: HashMap<i64, usize>,
}

/// A row by what it stands for: it stays the same when the rows change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RowId {
    Folder(usize),
    File(i64),
}

impl Tree {
    pub fn build(files: &[File]) -> Tree {
        let mut tree = Tree {
            folders: vec![Folder::default()],
            names: HashMap::new(),
            files: files.iter().map(|f| (f.index, f.clone())).collect(),
            folder_of: HashMap::new(),
        };
        let mut by_path: HashMap<String, usize> = HashMap::new();
        for file in files {
            let normalized = file.path.replace('\\', "/");
            let parts: Vec<&str> = normalized.split('/').filter(|p| !p.is_empty()).collect();
            let name = parts.last().map_or(file.path.clone(), |n| n.to_string());
            tree.names.insert(file.index, name.into());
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
                            name: segment.to_string().into(),
                            parent,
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
            tree.folder_of.insert(file.index, parent);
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

    fn picked_in(&self, id: usize, picked: &HashSet<i64>) -> usize {
        let files = self.folder_files(id);
        files.iter().filter(|i| picked.contains(i)).count()
    }

    /// How many folders there are, the root not counted.
    pub fn folder_count(&self) -> usize {
        self.folders.len().saturating_sub(1)
    }

    /// The folder a row is in; None at the top.
    pub fn parent(&self, row: RowId) -> Option<usize> {
        let parent = match row {
            RowId::Folder(id) => self.folders.get(id)?.parent,
            RowId::File(index) => *self.folder_of.get(&index)?,
        };
        (parent != 0).then_some(parent)
    }

    /// The names of a folder and those around it, the outermost first.
    pub fn folder_path(&self, id: usize) -> Vec<SharedString> {
        let mut names = Vec::new();
        let mut at = Some(id);
        while let Some(folder) = at.and_then(|id| Some((id, self.folders.get(id)?))) {
            names.push(folder.1.name.clone());
            at = self.parent(RowId::Folder(folder.0));
        }
        names.reverse();
        names
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortBy {
    Name,
    Size,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    pub by: SortBy,
    pub descending: bool,
}

impl Sort {
    pub const NAME: Sort = Sort {
        by: SortBy::Name,
        descending: false,
    };
    pub const SMALLEST: Sort = Sort {
        by: SortBy::Size,
        descending: false,
    };
    pub const LARGEST: Sort = Sort {
        by: SortBy::Size,
        descending: true,
    };

    fn apply<T: Copy>(
        self,
        list: &mut [T],
        name: impl Fn(T) -> SharedString,
        size: impl Fn(T) -> u64,
    ) {
        match (self.by, self.descending) {
            (SortBy::Name, descending) => {
                // a locale-like order: case-insensitive first
                list.sort_by_cached_key(|item| {
                    let name = name(*item);
                    (name.to_lowercase(), name)
                });
                if descending {
                    list.reverse();
                }
            }
            (SortBy::Size, false) => list.sort_by_key(|item| size(*item)),
            (SortBy::Size, true) => list.sort_by_key(|item| Reverse(size(*item))),
        }
    }
}

/// A visible row of the tree.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Folder {
        id: usize,
        depth: usize,
        name: SharedString,
        total: u64,
        selected: usize,
        count: usize,
        expanded: bool,
    },
    File {
        index: i64,
        depth: usize,
        name: SharedString,
        length: u64,
        selected: bool,
    },
}

impl Row {
    pub fn id(&self) -> RowId {
        match self {
            Row::Folder { id, .. } => RowId::Folder(*id),
            Row::File { index, .. } => RowId::File(*index),
        }
    }

    pub fn depth(&self) -> usize {
        match self {
            Row::Folder { depth, .. } | Row::File { depth, .. } => *depth,
        }
    }
}

/// Brings the ticks of `rows` up to date after a change of `selected` alone.
pub fn update_ticks(rows: &mut [Row], tree: &Tree, picked: &HashSet<i64>) {
    for row in rows {
        match row {
            Row::Folder { id, selected, .. } => *selected = tree.picked_in(*id, picked),
            Row::File {
                index, selected, ..
            } => *selected = picked.contains(index),
        }
    }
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
    walk.sort_folders(&mut roots);
    for root in roots {
        walk.folder(root, 0);
    }
    let mut files = walk.visible_files(0);
    walk.sort_files(&mut files);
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

    fn sort_files(&self, files: &mut [i64]) {
        let tree = self.tree;
        self.sort.apply(
            files,
            |index| tree.names.get(&index).cloned().unwrap_or_default(),
            |index| tree.files.get(&index).map_or(0, |f| f.length),
        );
    }

    fn sort_folders(&self, folders: &mut [usize]) {
        let all = &self.tree.folders;
        self.sort
            .apply(folders, |id| all[id].name.clone(), |id| all[id].total);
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
                .unwrap_or_else(|| file.path.clone().into()),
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
        let selected = tree.picked_in(id, self.selected);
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
        self.sort_folders(&mut children);
        for child in children {
            self.folder(child, depth + 1);
        }
        let mut files = self.visible_files(id);
        self.sort_files(&mut files);
        for index in files {
            self.file(index, depth + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Tree {
        let file = |index, path: &str, length| File {
            index,
            path: path.into(),
            length,
        };
        Tree::build(&[
            file(0, "b.bin", 50),
            file(1, "Extras/Art/Cover.png", 10),
            file(2, "Extras\\Art\\back.png", 30),
            file(3, "Extras/song.flac", 5),
            file(4, "Data/a.pak", 90),
            file(5, "A.txt", 1),
        ])
    }

    fn names(tree: &Tree, open: &[usize], search: &str, sort: Sort) -> Vec<String> {
        rows(
            tree,
            &HashSet::new(),
            &open.iter().copied().collect(),
            search,
            sort,
        )
        .iter()
        .map(|row| match row {
            Row::Folder { name, depth, .. } | Row::File { name, depth, .. } => {
                format!("{depth} {name}")
            }
        })
        .collect()
    }

    #[test]
    fn folders_come_first_in_the_chosen_order() {
        let tree = tree();
        let sorted = |sort| names(&tree, &[], "", sort);
        assert_eq!(
            sorted(Sort::LARGEST),
            ["0 Data", "0 Extras", "0 b.bin", "0 A.txt"]
        );
        assert_eq!(
            sorted(Sort::SMALLEST),
            ["0 Extras", "0 Data", "0 A.txt", "0 b.bin"]
        );
        assert_eq!(
            sorted(Sort::NAME),
            ["0 Data", "0 Extras", "0 A.txt", "0 b.bin"]
        );
        let descending = Sort {
            descending: true,
            ..Sort::NAME
        };
        assert_eq!(
            sorted(descending),
            ["0 Extras", "0 Data", "0 b.bin", "0 A.txt"]
        );
    }

    #[test]
    fn a_search_opens_the_folders_around_what_it_finds() {
        assert_eq!(
            names(&tree(), &[], " ART/", Sort::LARGEST),
            ["0 Extras", "1 Art", "2 Cover.png"]
        );
    }

    #[test]
    fn a_row_knows_the_folders_around_it() {
        let tree = tree();
        let art = tree.parent(RowId::File(2)).unwrap();
        assert_eq!(tree.folder_path(art), ["Extras", "Art"]);
        let extras = tree.parent(RowId::Folder(art)).unwrap();
        assert_eq!(tree.parent(RowId::Folder(extras)), None);
        assert_eq!(tree.parent(RowId::File(0)), None);
        assert_eq!(tree.folder_count(), 3);
    }
}
