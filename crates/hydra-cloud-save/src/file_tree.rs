//! The file browser's trees (the local tree with custom and unresolved
//! locations, and the side-by-side comparison tree for conflicts), plus the
//! expand state and the flattened visible rows, which the UI virtualizes.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use unicode_normalization::UnicodeNormalization;

use crate::model::{ComparisonStatus, CustomPath, UnresolvedCustomPath, V2Comparison, V2File};

#[derive(Clone, Debug, PartialEq)]
pub struct TreeRoot {
    pub id: String,
    pub name: String,
    pub raw_path: String,
    pub custom_path: Option<CustomPath>,
    pub unresolved_custom_path: Option<UnresolvedCustomPath>,
    pub removable_custom_raw_path: Option<String>,
    pub local_directory_path: Option<String>,
    pub has_local_files: bool,
    pub has_remote_files: bool,
    pub children: Vec<TreeNode>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TreeDirectory {
    pub id: String,
    pub name: String,
    pub local_directory_path: Option<String>,
    pub has_local_files: bool,
    pub has_remote_files: bool,
    pub children: Vec<TreeNode>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TreeFile {
    pub id: String,
    pub name: String,
    pub local_name: Option<String>,
    pub remote_name: Option<String>,
    pub local: Option<V2File>,
    pub remote: Option<V2File>,
    pub status: Option<ComparisonStatus>,
}

/// A root's or directory's child (roots only appear at the top).
#[derive(Clone, Debug, PartialEq)]
pub enum TreeNode {
    Directory(TreeDirectory),
    File(TreeFile),
}

impl TreeNode {
    pub fn id(&self) -> &str {
        match self {
            TreeNode::Directory(d) => &d.id,
            TreeNode::File(f) => &f.id,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            TreeNode::Directory(d) => &d.name,
            TreeNode::File(f) => &f.name,
        }
    }

    pub fn is_file(&self) -> bool {
        matches!(self, TreeNode::File(_))
    }
}

#[derive(Debug)]
struct Branch {
    is_root: bool,
    id: String,
    name: String,
    raw_path: String,
    custom_path: Option<CustomPath>,
    unresolved_custom_path: Option<UnresolvedCustomPath>,
    removable_custom_raw_path: Option<String>,
    local_directory_path: Option<String>,
    has_local_files: bool,
    has_remote_files: bool,
    branches: IndexMap<String, Branch>,
    files: Vec<TreeFile>,
}

impl Branch {
    fn directory(
        id: String,
        name: String,
        local_directory_path: Option<String>,
        has_local_files: bool,
        has_remote_files: bool,
    ) -> Self {
        Branch {
            is_root: false,
            id,
            name,
            raw_path: String::new(),
            custom_path: None,
            unresolved_custom_path: None,
            removable_custom_raw_path: None,
            local_directory_path,
            has_local_files,
            has_remote_files,
            branches: IndexMap::new(),
            files: Vec::new(),
        }
    }
}

fn json_id(parts: &[&str]) -> String {
    serde_json::to_string(parts).unwrap_or_default()
}

fn split_path(path: &str) -> Vec<String> {
    path.replace('\\', "/")
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .map(str::to_string)
        .collect()
}

fn is_retroarch_v2_path(raw_path: &str) -> bool {
    raw_path.starts_with("<emulator>/retroarch-v2/")
}

fn trim_trailing_separators(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
}

fn collapse_forward_separators(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut previous = false;
    for c in path.chars() {
        if c == '/' {
            if !previous {
                out.push(c);
            }
            previous = true;
        } else {
            out.push(c);
            previous = false;
        }
    }
    out
}

/// `/^[a-zA-Z]:<sep>/` with `sep` among the given separators.
fn starts_with_drive(path: &str, separators: &[u8]) -> bool {
    let b = path.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && separators.contains(&b[2])
}

/// Windows extended (`\\?\`) and UNC paths without their prefix, drive
/// paths with backslashes; others unchanged.
pub fn format_local_path(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    if normalized.to_lowercase().starts_with("//?/unc/") {
        return format!("\\\\{}", normalized[8..].replace('/', "\\"));
    }
    let without_prefix = normalized.strip_prefix("//?/").unwrap_or(&normalized);
    if starts_with_drive(without_prefix, b"/") {
        return without_prefix.replace('/', "\\");
    }
    path.to_string()
}

fn directory_path(path: &str) -> String {
    let trimmed = trim_trailing_separators(path);
    let Some(separator) = trimmed.rfind(['\\', '/']) else {
        return path.to_string();
    };
    if separator == 0 {
        return trimmed[..1].to_string();
    }
    if separator == 2 && starts_with_drive(trimmed, b"\\/") {
        return trimmed[..3].to_string();
    }
    trimmed[..separator].to_string()
}

fn absolute_path(file: &V2File) -> &str {
    file.absolute_path.as_deref().unwrap_or_default()
}

fn local_root_path(file: &V2File) -> String {
    if is_retroarch_v2_path(&file.raw_path) {
        return directory_path(absolute_path(file));
    }
    let levels = split_path(&file.relative_path).len().max(1);
    let mut root = absolute_path(file).to_string();
    for _ in 0..levels {
        root = directory_path(&root);
    }
    root
}

fn local_path_identity(path: &str) -> String {
    let normalized = format_local_path(path).replace('\\', "/");
    let is_windows = starts_with_drive(&normalized, b"/") || normalized.starts_with("//");
    let collapsed = collapse_forward_separators(&normalized);
    let trimmed = if collapsed.chars().count() > 1 {
        trim_trailing_separators(&collapsed).to_string()
    } else {
        collapsed
    };
    if is_windows {
        format!("windows:{}", trimmed.to_lowercase())
    } else {
        format!("unix:{trimmed}")
    }
}

fn join_path(root: &str, segments: &[String]) -> String {
    if segments.is_empty() {
        return root.to_string();
    }
    let b = root.as_bytes();
    let separator =
        if root.contains('\\') || (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':') {
            "\\"
        } else {
            "/"
        };
    format!(
        "{}{separator}{}",
        trim_trailing_separators(root),
        segments.join(separator)
    )
}

// ---- collation --------------------------------------------------------------

/// ICU's primary groups: spaces/punctuation/symbols, digits, then letters.
fn primary_group(c: char) -> u8 {
    if c.is_ascii_digit() {
        1
    } else if c.is_alphanumeric() {
        2
    } else {
        0
    }
}

/// Base letters: decomposed, combining marks dropped, lowercased.
fn base_chars(text: &str) -> Vec<char> {
    text.nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// The primary comparison: case and accents ignored, digit runs compared as
/// numbers when `numeric`.
fn primary_compare(left: &str, right: &str, numeric: bool) -> Ordering {
    let (a, b) = (base_chars(left), base_chars(right));
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if numeric && a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let start_a = i;
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            let start_b = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let trim = |run: &[char]| -> String {
                let s: String = run.iter().collect();
                let t = s.trim_start_matches('0');
                if t.is_empty() {
                    "0".into()
                } else {
                    t.into()
                }
            };
            let (x, y) = (trim(&a[start_a..i]), trim(&b[start_b..j]));
            let order = x.len().cmp(&y.len()).then_with(|| x.cmp(&y));
            if order != Ordering::Equal {
                return order;
            }
            continue;
        }
        let order = primary_group(a[i])
            .cmp(&primary_group(b[j]))
            .then_with(|| a[i].cmp(&b[j]));
        if order != Ordering::Equal {
            return order;
        }
        i += 1;
        j += 1;
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// Base letters first, then lowercase before uppercase, then code points.
fn locale_compare(left: &str, right: &str) -> Ordering {
    primary_compare(left, right, false)
        .then_with(|| {
            let lower_first = |s: &str| -> Vec<(bool, char)> {
                s.chars().map(|c| (c.is_uppercase(), c)).collect()
            };
            lower_first(left).cmp(&lower_first(right))
        })
        .then_with(|| left.cmp(right))
}

/// Directories before files, then by name (numeric, base sensitivity), then
/// by id.
fn compare_entries(left: (bool, &str, &str), right: (bool, &str, &str)) -> Ordering {
    let (left_file, left_name, left_id) = left;
    let (right_file, right_name, right_id) = right;
    if left_file != right_file {
        return if left_file {
            Ordering::Greater
        } else {
            Ordering::Less
        };
    }
    primary_compare(left_name, right_name, true).then_with(|| locale_compare(left_id, right_id))
}

fn compare_nodes(left: &TreeNode, right: &TreeNode) -> Ordering {
    compare_entries(
        (left.is_file(), left.name(), left.id()),
        (right.is_file(), right.name(), right.id()),
    )
}

fn compare_roots(left: &TreeRoot, right: &TreeRoot) -> Ordering {
    compare_entries(
        (false, &left.name, &left.id),
        (false, &right.name, &right.id),
    )
}

fn finalize_children(branch: Branch) -> Vec<TreeNode> {
    let mut children: Vec<TreeNode> = branch
        .branches
        .into_values()
        .map(|b| TreeNode::Directory(finalize_directory(b)))
        .chain(branch.files.into_iter().map(TreeNode::File))
        .collect();
    children.sort_by(compare_nodes);
    children
}

fn finalize_directory(branch: Branch) -> TreeDirectory {
    TreeDirectory {
        id: branch.id.clone(),
        name: branch.name.clone(),
        local_directory_path: branch.local_directory_path.clone(),
        has_local_files: branch.has_local_files,
        has_remote_files: branch.has_remote_files,
        children: finalize_children(branch),
    }
}

/// Finalizes a root's branch.
fn finalize_root(branch: Branch) -> TreeRoot {
    debug_assert!(branch.is_root);
    TreeRoot {
        id: branch.id.clone(),
        name: branch.name.clone(),
        raw_path: branch.raw_path.clone(),
        custom_path: branch.custom_path.clone(),
        unresolved_custom_path: branch.unresolved_custom_path.clone(),
        removable_custom_raw_path: branch.removable_custom_raw_path.clone(),
        local_directory_path: branch.local_directory_path.clone(),
        has_local_files: branch.has_local_files,
        has_remote_files: branch.has_remote_files,
        children: finalize_children(branch),
    }
}

fn finalize_roots(roots: IndexMap<String, Branch>) -> Vec<TreeRoot> {
    let mut out: Vec<TreeRoot> = roots.into_values().map(finalize_root).collect();
    out.sort_by(compare_roots);
    out
}

fn update_sources(
    branch: &mut Branch,
    local_directory_path: Option<String>,
    local: bool,
    remote: bool,
) {
    if branch.local_directory_path.is_none() {
        branch.local_directory_path = local_directory_path;
    }
    branch.has_local_files |= local;
    branch.has_remote_files |= remote;
}

fn find_root_key_by_raw_path(roots: &IndexMap<String, Branch>, raw_path: &str) -> Option<String> {
    roots
        .iter()
        .find(|(_, root)| root.raw_path == raw_path)
        .map(|(key, _)| key.clone())
}

// ---- comparison tree -------------------------------------------------------

fn add_comparison(
    roots: &mut IndexMap<String, Branch>,
    comparison: &V2Comparison,
    custom_paths: &HashMap<&str, &CustomPath>,
    unresolved_paths: &HashMap<&str, &UnresolvedCustomPath>,
) {
    let has_local = comparison.local.is_some();
    let has_remote = comparison.remote.is_some();
    let custom_path = custom_paths.get(comparison.raw_path.as_str()).copied();
    let unresolved = unresolved_paths.get(comparison.raw_path.as_str()).copied();
    let local_root = match &comparison.local {
        Some(local) => Some(local_root_path(local)),
        None => custom_path.map(|c| c.path.clone()),
    };

    let root_id = json_id(&[
        "comparison-root",
        &comparison.variant_id,
        &comparison.raw_path,
    ]);
    if let Some(existing) = roots.get_mut(&root_id) {
        update_sources(existing, local_root.clone(), has_local, has_remote);
    } else {
        let identity = comparison.local.as_ref().or(comparison.remote.as_ref());
        roots.insert(
            root_id.clone(),
            Branch {
                is_root: true,
                id: root_id.clone(),
                name: match identity {
                    Some(file) => format!("{} · {}", file.user_label, comparison.raw_path),
                    None => comparison.raw_path.clone(),
                },
                raw_path: comparison.raw_path.clone(),
                custom_path: custom_path.cloned(),
                unresolved_custom_path: unresolved.cloned(),
                removable_custom_raw_path: custom_path
                    .map(|c| c.raw_path.clone())
                    .or_else(|| unresolved.map(|u| u.raw_path.clone())),
                local_directory_path: local_root.clone(),
                has_local_files: has_local,
                has_remote_files: has_remote,
                branches: IndexMap::new(),
                files: Vec::new(),
            },
        );
    }

    let mut segments = split_path(&comparison.relative_path);
    let file_name = segments
        .pop()
        .unwrap_or_else(|| comparison.relative_path.clone());
    let mut parent = roots.get_mut(&root_id).expect("root inserted above");
    let mut directory_segments: Vec<String> = Vec::new();
    for segment in segments {
        directory_segments.push(segment);
        let mut id_parts = vec![
            "comparison-directory",
            comparison.variant_id.as_str(),
            comparison.raw_path.as_str(),
        ];
        id_parts.extend(directory_segments.iter().map(String::as_str));
        let directory_id = json_id(&id_parts);
        let local_directory_path = match (
            &comparison.local,
            is_retroarch_v2_path(&comparison.raw_path),
        ) {
            (Some(local), true) => Some(directory_path(absolute_path(local))),
            _ => local_root
                .as_deref()
                .filter(|r| !r.is_empty())
                .map(|r| join_path(r, &directory_segments)),
        };
        if let Some(existing) = parent.branches.get_mut(&directory_id) {
            update_sources(existing, local_directory_path, has_local, has_remote);
        } else {
            parent.branches.insert(
                directory_id.clone(),
                Branch::directory(
                    directory_id.clone(),
                    directory_segments.last().cloned().unwrap_or_default(),
                    local_directory_path,
                    has_local,
                    has_remote,
                ),
            );
        }
        parent = parent
            .branches
            .get_mut(&directory_id)
            .expect("directory inserted above");
    }

    parent.files.push(TreeFile {
        id: json_id(&[
            "comparison-file",
            &comparison.variant_id,
            &comparison.raw_path,
            &comparison.relative_path,
        ]),
        local_name: comparison
            .local
            .as_ref()
            .map(|f| f.display_name.clone().unwrap_or_else(|| file_name.clone())),
        remote_name: comparison
            .remote
            .as_ref()
            .map(|f| f.display_name.clone().unwrap_or_else(|| file_name.clone())),
        name: file_name,
        local: comparison.local.clone(),
        remote: comparison.remote.clone(),
        status: Some(comparison.status),
    });
}

pub fn filter_comparisons(
    comparisons: &[V2Comparison],
    show_only_changed: bool,
) -> Vec<V2Comparison> {
    comparisons
        .iter()
        .filter(|c| !show_only_changed || c.status != ComparisonStatus::Unchanged)
        .cloned()
        .collect()
}

pub fn build_comparison_tree(
    comparisons: &[V2Comparison],
    custom_paths: &[CustomPath],
    unresolved_custom_paths: &[UnresolvedCustomPath],
) -> Vec<TreeRoot> {
    let mut roots: IndexMap<String, Branch> = IndexMap::new();
    // new Map(entries): the last entry for a raw path wins
    let custom_by_raw: HashMap<&str, &CustomPath> = custom_paths
        .iter()
        .map(|c| (c.raw_path.as_str(), c))
        .collect();
    let unresolved_by_raw: HashMap<&str, &UnresolvedCustomPath> = unresolved_custom_paths
        .iter()
        .map(|u| (u.raw_path.as_str(), u))
        .collect();

    for comparison in comparisons {
        add_comparison(&mut roots, comparison, &custom_by_raw, &unresolved_by_raw);
    }

    for unresolved in unresolved_custom_paths {
        if roots.values().any(|r| r.raw_path == unresolved.raw_path) {
            continue;
        }
        let root_id = json_id(&["comparison-unresolved-root", &unresolved.raw_path]);
        roots.insert(
            root_id.clone(),
            Branch {
                is_root: true,
                id: root_id,
                name: unresolved
                    .path_hint
                    .clone()
                    .unwrap_or_else(|| unresolved.raw_path.clone()),
                raw_path: unresolved.raw_path.clone(),
                custom_path: None,
                unresolved_custom_path: Some(unresolved.clone()),
                removable_custom_raw_path: Some(unresolved.raw_path.clone()),
                local_directory_path: None,
                has_local_files: false,
                has_remote_files: !unresolved.registered,
                branches: IndexMap::new(),
                files: Vec::new(),
            },
        );
    }

    finalize_roots(roots)
}

// ---- local tree ------------------------------------------------------------

fn add_local_file(roots: &mut IndexMap<String, Branch>, file: &V2File) {
    let root_path = local_root_path(file);
    let root_identity = local_path_identity(&root_path);
    if !roots.contains_key(&root_identity) {
        roots.insert(
            root_identity.clone(),
            Branch {
                is_root: true,
                id: json_id(&["local-root", &root_identity]),
                name: root_path.clone(),
                raw_path: file.raw_path.clone(),
                custom_path: None,
                unresolved_custom_path: None,
                removable_custom_raw_path: None,
                local_directory_path: Some(root_path.clone()),
                has_local_files: true,
                has_remote_files: false,
                branches: IndexMap::new(),
                files: Vec::new(),
            },
        );
    }

    let mut segments = if is_retroarch_v2_path(&file.raw_path) {
        split_path(absolute_path(file))
            .last()
            .cloned()
            .into_iter()
            .collect()
    } else {
        split_path(&file.relative_path)
    };
    let file_name = segments.pop().unwrap_or_else(|| file.relative_path.clone());
    let mut parent = roots.get_mut(&root_identity).expect("root inserted above");
    let mut directory_segments: Vec<String> = Vec::new();
    for segment in segments {
        directory_segments.push(segment.clone());
        let local_directory_path = join_path(&root_path, &directory_segments);
        let directory_id = json_id(&[
            "local-directory",
            &local_path_identity(&local_directory_path),
        ]);
        if !parent.branches.contains_key(&directory_id) {
            parent.branches.insert(
                directory_id.clone(),
                Branch::directory(
                    directory_id.clone(),
                    segment,
                    Some(local_directory_path),
                    true,
                    false,
                ),
            );
        }
        parent = parent
            .branches
            .get_mut(&directory_id)
            .expect("directory inserted above");
    }

    parent.files.push(TreeFile {
        id: json_id(&[
            "local-file",
            &file.raw_path,
            &file.relative_path,
            absolute_path(file),
        ]),
        local_name: Some(
            file.display_name
                .clone()
                .unwrap_or_else(|| file_name.clone()),
        ),
        name: file_name,
        remote_name: None,
        local: Some(file.clone()),
        remote: None,
        status: None,
    });
}

fn add_custom_path_root(roots: &mut IndexMap<String, Branch>, custom_path: &CustomPath) {
    let root_identity = local_path_identity(&custom_path.path);
    if let Some(existing) = roots.get_mut(&root_identity) {
        existing.custom_path = Some(custom_path.clone());
        existing.removable_custom_raw_path = Some(custom_path.raw_path.clone());
        return;
    }
    roots.insert(
        root_identity.clone(),
        Branch {
            is_root: true,
            id: json_id(&["local-root", &root_identity]),
            name: custom_path.path.clone(),
            raw_path: custom_path.raw_path.clone(),
            custom_path: Some(custom_path.clone()),
            unresolved_custom_path: None,
            removable_custom_raw_path: Some(custom_path.raw_path.clone()),
            local_directory_path: Some(custom_path.path.clone()),
            has_local_files: false,
            has_remote_files: false,
            branches: IndexMap::new(),
            files: Vec::new(),
        },
    );
}

fn add_unresolved_root(
    roots: &mut IndexMap<String, Branch>,
    unresolved_roots: &mut HashMap<String, String>,
    unresolved: &UnresolvedCustomPath,
) {
    let raw_path = &unresolved.raw_path;
    if let Some(key) = find_root_key_by_raw_path(roots, raw_path) {
        let existing = roots.get_mut(&key).expect("found above");
        existing.unresolved_custom_path = Some(unresolved.clone());
        existing.removable_custom_raw_path = Some(raw_path.clone());
        unresolved_roots.insert(raw_path.clone(), key);
        return;
    }
    let root_identity = format!("unresolved:{raw_path}");
    roots.insert(
        root_identity.clone(),
        Branch {
            is_root: true,
            id: json_id(&["unresolved-custom-root", raw_path]),
            name: unresolved
                .path_hint
                .clone()
                .unwrap_or_else(|| raw_path.clone()),
            raw_path: raw_path.clone(),
            custom_path: None,
            unresolved_custom_path: Some(unresolved.clone()),
            removable_custom_raw_path: Some(raw_path.clone()),
            local_directory_path: None,
            has_local_files: false,
            has_remote_files: !unresolved.registered,
            branches: IndexMap::new(),
            files: Vec::new(),
        },
    );
    unresolved_roots.insert(raw_path.clone(), root_identity);
}

fn add_unresolved_remote_file(
    roots: &mut IndexMap<String, Branch>,
    unresolved_roots: &HashMap<String, String>,
    file: &V2File,
) {
    let Some(root) = unresolved_roots
        .get(&file.raw_path)
        .and_then(|key| roots.get_mut(key))
    else {
        return;
    };
    root.has_remote_files = true;
    let mut segments = split_path(&file.relative_path);
    let file_name = segments.pop().unwrap_or_else(|| file.relative_path.clone());
    let mut parent = root;
    let mut directory_segments: Vec<String> = Vec::new();
    for segment in segments {
        directory_segments.push(segment.clone());
        let mut id_parts = vec!["unresolved-remote-directory", file.raw_path.as_str()];
        id_parts.extend(directory_segments.iter().map(String::as_str));
        let directory_id = json_id(&id_parts);
        if let Some(existing) = parent.branches.get_mut(&directory_id) {
            existing.has_remote_files = true;
        } else {
            parent.branches.insert(
                directory_id.clone(),
                Branch::directory(directory_id.clone(), segment, None, false, true),
            );
        }
        parent = parent
            .branches
            .get_mut(&directory_id)
            .expect("directory inserted above");
    }
    parent.files.push(TreeFile {
        id: json_id(&[
            "unresolved-remote-file",
            &file.variant_id,
            &file.raw_path,
            &file.relative_path,
        ]),
        remote_name: Some(
            file.display_name
                .clone()
                .unwrap_or_else(|| file_name.clone()),
        ),
        name: file_name,
        local_name: None,
        local: None,
        remote: Some(file.clone()),
        status: None,
    });
}

pub fn build_local_tree(
    files: &[V2File],
    custom_paths: &[CustomPath],
    unresolved_custom_paths: &[UnresolvedCustomPath],
    remote_files: &[V2File],
) -> Vec<TreeRoot> {
    let mut roots: IndexMap<String, Branch> = IndexMap::new();
    let mut unresolved_roots: HashMap<String, String> = HashMap::new();
    for file in files {
        add_local_file(&mut roots, file);
    }
    for custom_path in custom_paths {
        add_custom_path_root(&mut roots, custom_path);
    }
    for unresolved in unresolved_custom_paths {
        add_unresolved_root(&mut roots, &mut unresolved_roots, unresolved);
    }
    for file in remote_files {
        add_unresolved_remote_file(&mut roots, &unresolved_roots, file);
    }
    finalize_roots(roots)
}

// ---- expand state and visible rows ------------------------------------------

/// The tree view's expanded branches: every root starts expanded, and roots
/// that appear later (a new custom location) are expanded too; branches the
/// user collapsed stay collapsed across refreshes.
#[derive(Clone, Debug, Default)]
pub struct ExpandState {
    expanded: HashSet<String>,
    previous_roots: HashSet<String>,
}

impl ExpandState {
    pub fn new(roots: &[TreeRoot]) -> Self {
        let ids: HashSet<String> = roots.iter().map(|r| r.id.clone()).collect();
        ExpandState {
            expanded: ids.clone(),
            previous_roots: ids,
        }
    }

    /// Expands roots that weren't there before.
    pub fn sync_roots(&mut self, roots: &[TreeRoot]) {
        let next: HashSet<String> = roots.iter().map(|r| r.id.clone()).collect();
        for id in &next {
            if !self.previous_roots.contains(id) {
                self.expanded.insert(id.clone());
            }
        }
        self.previous_roots = next;
    }

    pub fn toggle(&mut self, id: &str) {
        if !self.expanded.remove(id) {
            self.expanded.insert(id.to_string());
        }
    }

    pub fn is_expanded(&self, id: &str) -> bool {
        self.expanded.contains(id)
    }
}

/// One row of the tree view, in display order.
#[derive(Clone, Copy, Debug)]
pub enum RowNode<'a> {
    Root(&'a TreeRoot),
    Directory(&'a TreeDirectory),
    File(&'a TreeFile),
}

#[derive(Clone, Copy, Debug)]
pub struct VisibleRow<'a> {
    pub depth: usize,
    pub expanded: bool,
    pub node: RowNode<'a>,
}

fn push_children<'a>(
    out: &mut Vec<VisibleRow<'a>>,
    children: &'a [TreeNode],
    depth: usize,
    state: &ExpandState,
) {
    for child in children {
        match child {
            TreeNode::File(file) => out.push(VisibleRow {
                depth,
                expanded: false,
                node: RowNode::File(file),
            }),
            TreeNode::Directory(directory) => {
                let expanded = state.is_expanded(&directory.id);
                out.push(VisibleRow {
                    depth,
                    expanded,
                    node: RowNode::Directory(directory),
                });
                if expanded {
                    push_children(out, &directory.children, depth + 1, state);
                }
            }
        }
    }
}

/// The visible rows (children only under expanded branches).
pub fn visible_rows<'a>(roots: &'a [TreeRoot], state: &ExpandState) -> Vec<VisibleRow<'a>> {
    let mut out = Vec::new();
    for root in roots {
        let expanded = state.is_expanded(&root.id);
        out.push(VisibleRow {
            depth: 0,
            expanded,
            node: RowNode::Root(root),
        });
        if expanded {
            push_children(&mut out, &root.children, 1, state);
        }
    }
    out
}
