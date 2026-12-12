//! Theme selectors rewritten for the virtual DOM ([`crate::dom`]).
//!
//! The virtual DOM has no pointer or focus, so user-action pseudo-classes
//! become attributes the cascade sets on every element of a state pass
//! (`:hover` → `[data-hover]`), pseudo-elements are taken off the selector
//! and kept beside it (`::-webkit-scrollbar-thumb`), and `:root` becomes
//! `:is(html)` (dom_query's `:root` is the document node). The rest is
//! Servo's selector syntax, matched by dom_query.

/// The pseudo-elements the native UI has an equivalent for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PseudoElement {
    Before,
    After,
    Placeholder,
    Selection,
    Scrollbar,
    ScrollbarThumb,
    ScrollbarTrack,
    ProgressBar,
    ProgressValue,
    /// `::-webkit-slider-thumb` / `::-moz-range-thumb`.
    SliderThumb,
    /// `::-webkit-slider-runnable-track` / `::-moz-range-track`.
    SliderTrack,
    Other,
}

impl PseudoElement {
    fn from_name(name: &str) -> PseudoElement {
        match name {
            "before" => PseudoElement::Before,
            "after" => PseudoElement::After,
            "placeholder" | "-webkit-input-placeholder" | "-moz-placeholder" => {
                PseudoElement::Placeholder
            }
            "selection" | "-moz-selection" => PseudoElement::Selection,
            "-webkit-scrollbar" => PseudoElement::Scrollbar,
            "-webkit-scrollbar-thumb" => PseudoElement::ScrollbarThumb,
            "-webkit-scrollbar-track" | "-webkit-scrollbar-track-piece" => {
                PseudoElement::ScrollbarTrack
            }
            "-webkit-progress-bar" => PseudoElement::ProgressBar,
            "-webkit-progress-value" | "-moz-progress-bar" => PseudoElement::ProgressValue,
            "-webkit-slider-thumb" | "-moz-range-thumb" => PseudoElement::SliderThumb,
            "-webkit-slider-runnable-track" | "-moz-range-track" => PseudoElement::SliderTrack,
            _ => PseudoElement::Other,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CompiledSelector {
    /// The selector dom_query matches.
    pub dom: String,
    pub pseudo: Option<PseudoElement>,
    /// (ids, classes/attributes/pseudo-classes, types/pseudo-elements),
    /// packed so a larger number wins.
    pub specificity: u32,
}

/// Attributes standing in for user-action pseudo-classes.
pub const HOVER_ATTR: &str = "data-hover";
pub const ACTIVE_ATTR: &str = "data-active";
pub const FOCUS_ATTR: &str = "data-focus";
pub const CHECKED_ATTR: &str = "data-checked";
pub const DISABLED_ATTR: &str = "data-disabled";

pub fn compile(selector: &str) -> Option<CompiledSelector> {
    let mut pseudo = None;
    let dom = rewrite(selector, &mut pseudo)?;
    let dom = dom.trim();
    let dom = if dom.is_empty() || dom.ends_with(['>', '+', '~']) {
        format!("{dom}*")
    } else {
        dom.to_string()
    };
    let (a, b, c) = specificity(selector);
    Some(CompiledSelector {
        dom,
        pseudo,
        specificity: a.min(99) * 10_000 + b.min(99) * 100 + c.min(99),
    })
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_' || !c.is_ascii()
}

fn read_ident(chars: &[char], mut i: usize) -> (String, usize) {
    let mut out = String::new();
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            out.push(c);
            out.push(chars[i + 1]);
            i += 2;
        } else if is_ident_char(c) {
            out.push(c);
            i += 1;
        } else {
            break;
        }
    }
    (out, i)
}

/// The text between the parentheses at `chars[open]`, and the index after
/// the closing one.
fn read_parens(chars: &[char], open: usize) -> (String, usize) {
    let mut depth = 0;
    let mut quote: Option<char> = None;
    let mut i = open;
    let mut out = String::new();
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            if c == '\\' && i + 1 < chars.len() {
                out.push(c);
                out.push(chars[i + 1]);
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            out.push(c);
            i += 1;
            continue;
        }
        match c {
            '"' | '\'' => {
                quote = Some(c);
                out.push(c);
            }
            '(' => {
                depth += 1;
                if depth > 1 {
                    out.push(c);
                }
            }
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return (out, i + 1);
                }
                out.push(c);
            }
            _ => out.push(c),
        }
        i += 1;
    }
    (out, i)
}

fn rewrite(selector: &str, pseudo: &mut Option<PseudoElement>) -> Option<String> {
    let chars: Vec<char> = selector.chars().collect();
    let mut out = String::with_capacity(selector.len() + 16);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' if i + 1 < chars.len() => {
                out.push(c);
                out.push(chars[i + 1]);
                i += 2;
            }
            '[' => {
                // copy the attribute selector through, strings included
                let mut quote: Option<char> = None;
                while i < chars.len() {
                    let ch = chars[i];
                    out.push(ch);
                    i += 1;
                    match quote {
                        Some(q) if ch == q => quote = None,
                        Some(_) => {}
                        None if ch == '"' || ch == '\'' => quote = Some(ch),
                        None if ch == ']' => break,
                        None => {}
                    }
                }
            }
            ':' => {
                let double = chars.get(i + 1) == Some(&':');
                let start = if double { i + 2 } else { i + 1 };
                let (name, after) = read_ident(&chars, start);
                let name_lower = name.to_ascii_lowercase();
                let has_args = chars.get(after) == Some(&'(');
                let (args, next) = if has_args {
                    read_parens(&chars, after)
                } else {
                    (String::new(), after)
                };
                let legacy_element = matches!(
                    name_lower.as_str(),
                    "before" | "after" | "first-line" | "first-letter"
                );
                if double || legacy_element {
                    *pseudo = Some(PseudoElement::from_name(&name_lower));
                    i = next;
                    continue;
                }
                match name_lower.as_str() {
                    "hover" => out.push_str(&format!("[{HOVER_ATTR}]")),
                    "active" => out.push_str(&format!("[{ACTIVE_ATTR}]")),
                    "focus" | "focus-visible" | "focus-within" => {
                        out.push_str(&format!("[{FOCUS_ATTR}]"))
                    }
                    "checked" => out.push_str(&format!("[{CHECKED_ATTR}]")),
                    "disabled" => out.push_str(&format!("[{DISABLED_ATTR}]")),
                    "enabled" => out.push_str(&format!(":not([{DISABLED_ATTR}])")),
                    "root" => out.push_str(":is(html)"),
                    // the notification window's shadow root: the document's
                    "host" => out.push_str(":is(html)"),
                    // fields show their placeholder (they're empty) as the
                    // theme is drawn
                    "placeholder-shown" => out.push_str(":is(input, textarea)"),
                    // popups, pickers and autofill aren't modeled: no match
                    "open" | "popover-open" | "modal" | "autofill" | "-webkit-autofill"
                    | "picker-open" | "window-inactive" | "horizontal" | "lang" => {
                        out.push_str(":not(*)")
                    }
                    // a scrollbar's own states (the UI's bars are vertical)
                    "vertical" | "start" | "end" | "increment" | "decrement" | "single-button"
                    | "double-button" | "no-button" | "corner-present" => {}
                    "not" | "is" | "where" | "has" | "-webkit-any" | "matches" | "-moz-any" => {
                        let mut inner_pseudo = None;
                        let inner = crate::css::split_top_level(&args, ',')
                            .iter()
                            .filter_map(|s| rewrite(s, &mut inner_pseudo))
                            .collect::<Vec<_>>();
                        if inner.is_empty() {
                            return None;
                        }
                        let name = match name_lower.as_str() {
                            "-webkit-any" | "matches" | "-moz-any" => "is",
                            other => other,
                        };
                        out.push_str(&format!(":{name}({})", inner.join(", ")));
                    }
                    _ => {
                        out.push(':');
                        out.push_str(&name);
                        if has_args {
                            out.push('(');
                            out.push_str(&args);
                            out.push(')');
                        }
                    }
                }
                i = next;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    Some(out)
}

/// Selectors Level 4 specificity of one complex selector.
fn specificity(selector: &str) -> (u32, u32, u32) {
    let chars: Vec<char> = selector.chars().collect();
    let (mut a, mut b, mut c) = (0, 0, 0);
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        match ch {
            '#' => {
                let (_, next) = read_ident(&chars, i + 1);
                a += 1;
                i = next;
            }
            '.' => {
                let (_, next) = read_ident(&chars, i + 1);
                b += 1;
                i = next;
            }
            '[' => {
                while i < chars.len() && chars[i] != ']' {
                    i += 1;
                }
                b += 1;
                i += 1;
            }
            ':' => {
                let double = chars.get(i + 1) == Some(&':');
                let start = if double { i + 2 } else { i + 1 };
                let (name, after) = read_ident(&chars, start);
                let name = name.to_ascii_lowercase();
                let (args, next) = if chars.get(after) == Some(&'(') {
                    read_parens(&chars, after)
                } else {
                    (String::new(), after)
                };
                if double
                    || matches!(
                        name.as_str(),
                        "before" | "after" | "first-line" | "first-letter"
                    )
                {
                    c += 1;
                } else {
                    match name.as_str() {
                        "where" => {}
                        "not" | "is" | "has" | "-webkit-any" | "matches" | "-moz-any" => {
                            let max = crate::css::split_top_level(&args, ',')
                                .iter()
                                .map(|s| specificity(s))
                                .max()
                                .unwrap_or_default();
                            a += max.0;
                            b += max.1;
                            c += max.2;
                        }
                        _ => b += 1,
                    }
                }
                i = next;
            }
            '*' | ' ' | '>' | '+' | '~' | '\t' | '\n' | '|' => i += 1,
            ch if is_ident_char(ch) || ch == '\\' => {
                let (_, next) = read_ident(&chars, i);
                c += 1;
                i = next.max(i + 1);
            }
            _ => i += 1,
        }
    }
    (a, b, c)
}
