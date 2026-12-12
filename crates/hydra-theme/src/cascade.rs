//! The cascade over the virtual DOM: which theme declarations win on each
//! slot, per user-action state and pseudo-element, with custom properties
//! inherited and `var()` substituted.
//!
//! Only the theme's own rules take part. A property the theme leaves alone
//! keeps the native default, which is what the stylesheet store themes were
//! written against gives it, and the theme (injected last) wins ties
//! against that stylesheet's rules.

use std::collections::HashMap;

use dom_query::{Document, Matcher};

use crate::css::{Declaration, Stylesheet};
use crate::dom::{self, Node};
use crate::selector::{self, ACTIVE_ATTR, FOCUS_ATTR, HOVER_ATTR, PseudoElement};
use crate::values;

/// A user-action state. Each is its own pass over the DOM with every
/// element in that state, so `.a:hover .b` applies to `.b`'s hover style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Normal,
    Hover,
    /// Pressed (hovered too, as a pointer press is).
    Active,
    Focus,
}

impl State {
    pub const ALL: [State; 4] = [State::Normal, State::Hover, State::Active, State::Focus];

    fn index(self) -> usize {
        match self {
            State::Normal => 0,
            State::Hover => 1,
            State::Active => 2,
            State::Focus => 3,
        }
    }
}

/// One element's winning declarations (longhands, values substituted).
#[derive(Clone, Debug, Default)]
pub struct Computed {
    pub props: HashMap<String, String>,
    /// `color` and `font-family` as inherited from the closest ancestor (or
    /// the element itself) that the theme sets them on.
    pub inherited: HashMap<&'static str, String>,
    /// The custom properties in scope, kept only for an animated element
    /// (its keyframes' `var()`s).
    pub vars: HashMap<String, String>,
}

impl Computed {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.props.get(name).map(String::as_str)
    }

    pub fn is_empty(&self) -> bool {
        self.props.is_empty()
    }
}

const INHERITED: [&str; 3] = ["color", "font-family", "font-size"];

#[derive(Default)]
pub struct Cascade {
    /// slot → state → pseudo-element → computed.
    slots: HashMap<String, [HashMap<Option<PseudoElement>, Computed>; 4]>,
}

struct CompiledRule {
    matcher: Matcher,
    pseudo: Option<PseudoElement>,
    specificity: u32,
    rule: usize,
    order: usize,
    state_sensitive: bool,
}

/// A matched rule on a node, for sorting.
#[derive(Clone, Copy)]
struct Hit {
    specificity: u32,
    order: usize,
    rule: usize,
    pseudo: Option<PseudoElement>,
    state_sensitive: bool,
}

/// What of a stylesheet the cascade could use, for audits.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// Selectors the selector engine can't parse (as written).
    pub unsupported: Vec<String>,
    /// Selectors that match no element of the virtual DOM in any state.
    pub unmatched: Vec<String>,
    /// Selectors that match at least one element.
    pub matched: Vec<String>,
}

impl Cascade {
    pub fn compute(sheet: &Stylesheet) -> Cascade {
        Self::compute_with_report(sheet).0
    }

    pub fn compute_with_report(sheet: &Stylesheet) -> (Cascade, Report) {
        let mut report = Report::default();
        let mut sources: Vec<&str> = Vec::new();
        let nodes = dom::nodes();
        let focus_classes: Vec<&str> = nodes
            .iter()
            .flat_map(|n| n.focus_classes.iter().map(String::as_str))
            .collect();

        let mut compiled = Vec::new();
        let mut order = 0;
        for (rule_index, rule) in sheet.rules.iter().enumerate() {
            for selector in &rule.selectors {
                order += 1;
                let Some(c) = selector::compile(selector) else {
                    report.unsupported.push(selector.clone());
                    continue;
                };
                let Ok(matcher) = Matcher::new(&c.dom) else {
                    log::debug!("theme css: unsupported selector {selector:?}");
                    report.unsupported.push(selector.clone());
                    continue;
                };
                sources.push(selector);
                let state_sensitive = c.dom.contains(HOVER_ATTR)
                    || c.dom.contains(ACTIVE_ATTR)
                    || c.dom.contains(FOCUS_ATTR)
                    || focus_classes.iter().any(|f| c.dom.contains(f));
                compiled.push(CompiledRule {
                    matcher,
                    pseudo: c.pseudo,
                    specificity: c.specificity,
                    rule: rule_index,
                    order,
                    state_sensitive,
                });
            }
        }

        let mut hit_any = vec![false; compiled.len()];
        // hits[state][node]
        let mut hits: Vec<Vec<Vec<Hit>>> = Vec::with_capacity(4);
        let mut normal_insensitive: Option<Vec<Vec<Hit>>> = None;
        for state in State::ALL {
            let doc = build(&nodes, state);
            let mut per_node: Vec<Vec<Hit>> = match &normal_insensitive {
                Some(base) => base.clone(),
                None => vec![Vec::new(); nodes.len()],
            };
            for (rule_i, rule) in compiled.iter().enumerate() {
                if normal_insensitive.is_some() && !rule.state_sensitive {
                    continue;
                }
                for node in doc.select_matcher(&rule.matcher).nodes() {
                    hit_any[rule_i] = true;
                    let Some(n) = node.attr("data-n").and_then(|v| v.parse::<usize>().ok()) else {
                        continue;
                    };
                    per_node[n].push(Hit {
                        specificity: rule.specificity,
                        order: rule.order,
                        rule: rule.rule,
                        pseudo: rule.pseudo,
                        state_sensitive: rule.state_sensitive,
                    });
                }
            }
            if state == State::Normal {
                // the state-independent rules' hits, reused by the other passes
                let base: Vec<Vec<Hit>> = per_node
                    .iter()
                    .map(|h| {
                        h.iter()
                            .copied()
                            .filter(|hit| !hit.state_sensitive)
                            .collect()
                    })
                    .collect();
                normal_insensitive = Some(base);
            }
            hits.push(per_node);
        }

        let mut slots: HashMap<String, [HashMap<Option<PseudoElement>, Computed>; 4]> =
            HashMap::new();
        for state in State::ALL {
            let per_node = &hits[state.index()];
            // custom properties and inherited properties, parents first
            let mut env: Vec<HashMap<String, String>> = vec![HashMap::new(); nodes.len()];
            let mut own: Vec<HashMap<String, String>> = vec![HashMap::new(); nodes.len()];
            let mut inherited: Vec<HashMap<&'static str, String>> =
                vec![HashMap::new(); nodes.len()];
            for (i, node) in nodes.iter().enumerate() {
                let parent_vars = node.parent.map(|p| env[p].clone()).unwrap_or_default();
                let decls = ordered(sheet, &per_node[i], None);
                env[i] = element_vars(parent_vars, &decls);
                own[i] = resolve(&decls, &env[i]);
                let mut inh = node
                    .parent
                    .map(|p| inherited[p].clone())
                    .unwrap_or_default();
                for name in INHERITED {
                    if let Some(v) = own[i].get(name) {
                        if v.eq_ignore_ascii_case("inherit") {
                            continue;
                        }
                        inh.insert(name, v.clone());
                    }
                }
                inherited[i] = inh;
            }
            for (i, node) in nodes.iter().enumerate() {
                let Some(slot) = &node.slot else { continue };
                let entry = slots.entry(slot.clone()).or_default();
                let mut pseudos: Vec<Option<PseudoElement>> =
                    per_node[i].iter().map(|h| h.pseudo).collect();
                pseudos.sort_by_key(|p| p.map(|p| p as u8 + 1).unwrap_or(0));
                pseudos.dedup();
                if !pseudos.contains(&None) {
                    pseudos.insert(0, None);
                }
                for pseudo in pseudos {
                    let (props, vars) = if pseudo.is_none() {
                        (own[i].clone(), None)
                    } else {
                        let decls = ordered(sheet, &per_node[i], pseudo);
                        let vars = element_vars(env[i].clone(), &decls);
                        (resolve(&decls, &vars), Some(vars))
                    };
                    let vars = if props.contains_key("animation-name") {
                        vars.unwrap_or_else(|| env[i].clone())
                    } else {
                        HashMap::new()
                    };
                    let computed = Computed {
                        props,
                        inherited: inherited[i].clone(),
                        vars,
                    };
                    if pseudo.is_none() || !computed.is_empty() {
                        entry[state.index()].insert(pseudo, computed);
                    }
                }
            }
        }
        for (i, hit) in hit_any.iter().enumerate() {
            let selector = sources[i].to_string();
            if *hit {
                report.matched.push(selector);
            } else {
                report.unmatched.push(selector);
            }
        }
        (Cascade { slots }, report)
    }

    /// The slot's style in `state` (and on `pseudo`), if the theme matches it.
    pub fn get(
        &self,
        slot: &str,
        state: State,
        pseudo: Option<PseudoElement>,
    ) -> Option<&Computed> {
        self.slots.get(slot)?[state.index()].get(&pseudo)
    }
}

/// The skeleton as a dom_query document, every element numbered
/// (`data-n`) and in `state`.
fn build(nodes: &[Node], state: State) -> Document {
    let doc = Document::default();
    let mut refs = Vec::with_capacity(nodes.len());
    for (i, node) in nodes.iter().enumerate() {
        let el = doc.tree.new_element(&node.tag);
        el.set_attr("data-n", &i.to_string());
        if let Some(id) = &node.id {
            el.set_attr("id", id);
        }
        let mut classes = node.classes.clone();
        if state == State::Focus {
            classes.extend(node.focus_classes.iter().cloned());
        }
        if !classes.is_empty() {
            el.set_attr("class", &classes.join(" "));
        }
        for attr in &node.attrs {
            el.set_attr(attr, "");
        }
        match state {
            State::Normal => {}
            State::Hover => el.set_attr(HOVER_ATTR, ""),
            State::Active => {
                el.set_attr(HOVER_ATTR, "");
                el.set_attr(ACTIVE_ATTR, "");
            }
            State::Focus => el.set_attr(FOCUS_ATTR, ""),
        }
        match node.parent {
            Some(p) => {
                let parent: &dom_query::NodeRef = &refs[p];
                parent.append_child(&el);
            }
            None => doc.root().append_child(&el),
        }
        refs.push(el);
    }
    drop(refs);
    doc
}

/// The declarations of `hits` on `pseudo`, in cascade order: normal ones by
/// specificity then source order, then the `!important` ones.
fn ordered<'a>(
    sheet: &'a Stylesheet,
    hits: &[Hit],
    pseudo: Option<PseudoElement>,
) -> Vec<&'a Declaration> {
    let mut matched: Vec<&Hit> = hits.iter().filter(|h| h.pseudo == pseudo).collect();
    matched.sort_by_key(|h| (h.specificity, h.order));
    let mut normal = Vec::new();
    let mut important = Vec::new();
    for hit in matched {
        for decl in &sheet.rules[hit.rule].declarations {
            if decl.important {
                important.push(decl);
            } else {
                normal.push(decl);
            }
        }
    }
    normal.extend(important);
    normal
}

/// Declarations to longhands: `var()` substituted, shorthands expanded, the
/// last one winning.
/// An element's custom properties: its parent's (already resolved) with its
/// own declared ones resolved here, so a child that redefines `--base`
/// doesn't change what an inherited `--accent: var(--base)` resolved to.
/// One that can't resolve (a cycle, a missing variable without fallback) is
/// guaranteed-invalid: dropped.
fn element_vars(
    parent: HashMap<String, String>,
    decls: &[&Declaration],
) -> HashMap<String, String> {
    let own: Vec<&Declaration> = decls
        .iter()
        .copied()
        .filter(|d| d.name.starts_with("--"))
        .collect();
    if own.is_empty() {
        return parent;
    }
    let mut raw = parent.clone();
    for decl in &own {
        raw.insert(decl.name.clone(), decl.value.clone());
    }
    let lookup = |name: &str| raw.get(name).cloned();
    let mut out = parent;
    for decl in &own {
        match raw
            .get(&decl.name)
            .and_then(|v| values::substitute_vars(v, &lookup))
        {
            Some(v) => out.insert(decl.name.clone(), v),
            None => out.remove(&decl.name),
        };
    }
    out
}

fn resolve(decls: &[&Declaration], vars: &HashMap<String, String>) -> HashMap<String, String> {
    let lookup = |name: &str| vars.get(name).cloned();
    let mut props = HashMap::new();
    for decl in decls {
        if decl.name.starts_with("--") {
            continue;
        }
        let Some(value) = values::substitute_vars(&decl.value, &lookup) else {
            continue;
        };
        let lower = value.trim().to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "initial" | "unset" | "revert" | "revert-layer"
        ) {
            // back to the native default
            if let Some(longhands) = values::expand_shorthand(&decl.name, "initial") {
                for (name, _) in longhands {
                    props.remove(&name);
                }
            }
            props.remove(&decl.name);
            continue;
        }
        match values::expand_shorthand(&decl.name, &value) {
            Some(longhands) => {
                for (name, v) in longhands {
                    if valid(&name, &v) {
                        props.insert(name, v);
                    }
                }
            }
            None => {
                if valid(&decl.name, &value) {
                    props.insert(decl.name.clone(), value);
                }
            }
        }
    }
    props
}

/// Whether a declaration's value parses for its property, for the
/// properties whose values are checked here (colors, font weight,
/// opacity): an invalid one is dropped at parse time in CSS, so an earlier
/// valid declaration stays. Other properties pass.
fn valid(name: &str, value: &str) -> bool {
    let v = value.trim().to_ascii_lowercase();
    let v = v.trim_end_matches("!important").trim();
    if matches!(v, "inherit" | "currentcolor" | "transparent" | "none") {
        return true;
    }
    match name {
        "color"
        | "background-color"
        | "outline-color"
        | "fill"
        | "caret-color"
        | "border-top-color"
        | "border-right-color"
        | "border-bottom-color"
        | "border-left-color" => values::parse_color(v).is_some(),
        "font-weight" => {
            matches!(v, "bolder" | "lighter") || values::parse_font_weight(v).is_some()
        }
        "opacity" => values::parse_alpha(v).is_some(),
        _ => true,
    }
}
