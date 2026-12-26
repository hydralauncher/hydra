//! The Proton versions to choose from, for all games (Settings) or for one
//! (its Compatibility tab): Auto first, then a chosen version that isn't
//! installed any more, then the installed ones.

use std::path::Path;

use gpui::{App, SharedString};

use super::tv_dialog::TvButton;
use crate::app::tr_with;
use crate::big_picture::components::exact;
use crate::big_picture::nav::Handler;
use crate::game::compat::{Proton, Tools, proton_source};

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub name: SharedString,
    pub detail: SharedString,
    /// "" is Auto.
    pub path: String,
    pub chosen: bool,
    /// Chosen before, not installed any more.
    pub gone: bool,
}

/// The folder's name: a Proton version's own name for itself.
pub fn folder_name(path: &str) -> SharedString {
    Path::new(path)
        .file_name()
        .map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
        .into()
}

/// The saved choice names a Proton folder that is there no more. A folder
/// that works but isn't listed still counts, as it does for a launch.
pub fn is_gone(chosen: &str, tools: Option<&Tools>) -> bool {
    !chosen.is_empty()
        && tools.is_some_and(|tools| !tools.proton.iter().any(|v| v.path == chosen))
        && !hydra_launch::umu::is_valid_proton_path(Path::new(chosen))
}

/// The installed versions; two with one name also say where they are.
fn installed(versions: &[Proton], home: Option<&Path>) -> Vec<(SharedString, SharedString)> {
    versions
        .iter()
        .map(|version| {
            let twins: Vec<&Proton> = versions
                .iter()
                .filter(|v| v.name == version.name && v.path != version.path)
                .collect();
            let detail = if twins.is_empty() {
                version.source.clone()
            } else {
                let place = steam_folder(&version.path, home);
                // two in one Steam folder: only the whole path tells them apart
                let same = |v: &&Proton| steam_folder(&v.path, home) == place;
                let place = if twins.iter().any(same) {
                    version.path.clone()
                } else {
                    place
                };
                tr_with(
                    "big_picture.compat_proton_in",
                    &[
                        ("source", version.source.to_string().into()),
                        ("folder", place.into()),
                    ],
                )
            };
            (version.name.clone(), detail)
        })
        .collect()
}

/// The Steam folder a Proton version is in, "~" for the home folder.
fn steam_folder(path: &str, home: Option<&Path>) -> String {
    let path = path.replace('\\', "/");
    let end = ["/compatibilitytools.d/", "/steamapps/"]
        .iter()
        .find_map(|part| path.find(part))
        .or_else(|| path.rfind('/'))
        .unwrap_or(path.len());
    let folder = &path[..end];
    if folder.contains("/com.valvesoftware.Steam/") {
        return "Flatpak Steam".into();
    }
    let home = home
        .map(|home| home.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    match folder.strip_prefix(home.trim_end_matches('/')) {
        Some(rest) if !home.is_empty() && rest.starts_with('/') => format!("~{rest}"),
        _ => folder.to_string(),
    }
}

/// `auto`: Auto's name and detail; `gone_detail`: what a version that isn't
/// installed any more means.
pub fn choices(
    auto: (SharedString, SharedString),
    chosen: &str,
    gone_detail: &str,
    tools: Option<&Tools>,
) -> Vec<Choice> {
    let versions = tools.map(|t| t.proton.as_slice()).unwrap_or_default();
    let mut list = vec![Choice {
        name: auto.0,
        detail: auto.1,
        path: String::new(),
        chosen: chosen.is_empty(),
        gone: false,
    }];
    if !chosen.is_empty() && !versions.iter().any(|v| v.path == chosen) {
        let gone = is_gone(chosen, tools);
        list.push(Choice {
            name: folder_name(chosen),
            detail: if gone {
                exact(gone_detail)
            } else {
                proton_source(chosen, false)
            },
            path: chosen.to_string(),
            chosen: true,
            gone,
        });
    }
    let details = installed(versions, tools.and_then(|tools| tools.home.as_deref()));
    list.extend(
        versions
            .iter()
            .zip(details)
            .map(|(version, (name, detail))| Choice {
                name,
                detail,
                path: version.path.clone(),
                chosen: version.path == chosen,
                gone: false,
            }),
    );
    list
}

impl Choice {
    /// Its focus id among `list`'s.
    pub fn id(&self, list: &str) -> String {
        if self.path.is_empty() {
            return format!("{list}-auto");
        }
        let token: String = self
            .path
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        format!("{list}-{token}")
    }

    /// Its row; `pick` gets the choice's folder.
    pub fn button(&self, list: &str, pick: impl Fn(String, &mut App) + 'static) -> TvButton {
        let path = self.path.clone();
        let button = TvButton::new(self.id(list), self.name.clone())
            .radio(self.chosen)
            .detail(Some(self.detail.clone()))
            .on_click(Handler::new(move |_, cx| pick(path.clone(), cx)));
        if self.gone {
            button.trailing_icon("warning-circle-fill")
        } else {
            button
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_says_which_steam_it_is_in() {
        let home = Path::new("/home/deck");
        let of = |path: &str| steam_folder(path, Some(home));
        assert_eq!(
            of("/home/deck/.local/share/Steam/compatibilitytools.d/GE-Proton10-25"),
            "~/.local/share/Steam"
        );
        assert_eq!(
            of(
                "/home/deck/.var/app/com.valvesoftware.Steam/data/Steam/compatibilitytools.d/GE-Proton10-25"
            ),
            "Flatpak Steam"
        );
        assert_eq!(
            of("/run/media/deck/SD/steamapps/common/Proton 9.0"),
            "/run/media/deck/SD"
        );
        assert_eq!(steam_folder("/opt/proton/GE", None), "/opt/proton");
        assert_eq!(folder_name("/opt/proton/GE-Proton9-20"), "GE-Proton9-20");
    }
}
