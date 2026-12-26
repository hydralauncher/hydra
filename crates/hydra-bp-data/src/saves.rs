//! Choices on their way to the account. The screen shows a choice at once;
//! the account gets one request per game at a time, and what the player
//! chose meanwhile goes out after it. A choice stays here until the library
//! read after its answer shows it.

use std::collections::HashMap;

/// The choices of one kind (a game's collections, whether it is concealed),
/// by game.
#[derive(Debug)]
pub struct Saves<V> {
    entries: HashMap<String, Save<V>>,
}

impl<V> Default for Saves<V> {
    fn default() -> Self {
        Saves {
            entries: HashMap::new(),
        }
    }
}

#[derive(Debug)]
struct Save<V> {
    /// What the screen shows.
    wanted: V,
    /// What the running request asks for.
    sending: Option<V>,
    /// What the account said yes to last, not in the library yet.
    saved: Option<V>,
    /// The library load that shows it.
    shown_by: Option<u64>,
}

/// What to do after an answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Next<V> {
    /// The choice changed meanwhile: ask for this one.
    Send(V),
    Saved(V),
    /// The screen is back on what the account has.
    Failed,
}

impl<V: Clone + PartialEq> Saves<V> {
    /// The player chose `value` for `game`. Returns what to ask the account
    /// for now: nothing while a request runs, [`Saves::answered`] says what
    /// follows it.
    #[must_use]
    pub fn choose(&mut self, game: &str, value: V) -> Option<V> {
        let save = self.entries.entry(game.to_string()).or_insert(Save {
            wanted: value.clone(),
            sending: None,
            saved: None,
            shown_by: None,
        });
        save.wanted = value.clone();
        save.shown_by = None;
        if save.sending.is_some() {
            return None;
        }
        save.sending = Some(value.clone());
        Some(value)
    }

    /// The account answered the request for `game`. The library load
    /// `next_load` starts after this and shows what the account has.
    pub fn answered(&mut self, game: &str, ok: bool, next_load: u64) -> Next<V> {
        let Some(save) = self.entries.get_mut(game) else {
            return Next::Failed;
        };
        let sent = save.sending.take();
        if ok {
            save.saved = sent.clone();
        }
        if sent.as_ref() != Some(&save.wanted) {
            save.sending = Some(save.wanted.clone());
            return Next::Send(save.wanted.clone());
        }
        if ok {
            save.shown_by = Some(next_load);
            return Next::Saved(save.wanted.clone());
        }
        match save.saved.clone() {
            Some(saved) => {
                save.wanted = saved;
                save.shown_by = Some(next_load);
            }
            None => {
                self.entries.remove(game);
            }
        }
        Next::Failed
    }

    /// The library load `load` is on the screen: it has the answered choices
    /// it was started after.
    pub fn library_loaded(&mut self, load: u64) {
        self.entries
            .retain(|_, save| save.shown_by.is_none_or(|shown_by| shown_by > load));
    }

    /// The choice that isn't in the library yet.
    pub fn wanted(&self, game: &str) -> Option<&V> {
        self.entries.get(game).map(|save| &save.wanted)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn a_quick_second_choice_is_sent_after_the_first() {
        let mut saves = Saves::default();
        assert_eq!(saves.choose("g", ids(&["a"])), Some(ids(&["a"])));
        assert_eq!(saves.choose("g", ids(&["a", "b"])), None);
        assert_eq!(saves.wanted("g"), Some(&ids(&["a", "b"])));
        assert_eq!(saves.answered("g", true, 1), Next::Send(ids(&["a", "b"])));
        assert_eq!(saves.answered("g", true, 2), Next::Saved(ids(&["a", "b"])));
    }

    #[test]
    fn a_choice_taken_back_while_it_is_sent_is_taken_back_on_the_account() {
        let mut saves = Saves::default();
        let _ = saves.choose("g", true);
        assert_eq!(saves.choose("g", false), None);
        assert_eq!(saves.answered("g", true, 1), Next::Send(false));
        assert_eq!(saves.answered("g", true, 1), Next::Saved(false));
    }

    #[test]
    fn a_choice_stays_until_a_library_read_after_its_answer() {
        let mut saves = Saves::default();
        let _ = saves.choose("g", true);
        saves.library_loaded(6);
        assert_eq!(saves.wanted("g"), Some(&true));
        saves.answered("g", true, 8);
        // this read started before the answer
        saves.library_loaded(7);
        assert_eq!(saves.wanted("g"), Some(&true));
        saves.library_loaded(8);
        assert!(saves.is_empty());
    }

    #[test]
    fn a_failure_goes_back_to_what_the_account_has() {
        let mut saves = Saves::default();
        let _ = saves.choose("g", ids(&["a"]));
        assert_eq!(saves.answered("g", false, 1), Next::Failed);
        assert!(saves.is_empty(), "the library has it");

        // the first change was saved, the second one wasn't
        let _ = saves.choose("g", ids(&["a"]));
        let _ = saves.choose("g", ids(&["a", "b"]));
        saves.answered("g", true, 1);
        assert_eq!(saves.answered("g", false, 2), Next::Failed);
        assert_eq!(saves.wanted("g"), Some(&ids(&["a"])));
        saves.library_loaded(2);
        assert!(saves.is_empty());
    }

    #[test]
    fn games_do_not_wait_for_each_other() {
        let mut saves = Saves::default();
        assert!(saves.choose("g", true).is_some());
        assert!(saves.choose("h", true).is_some());
        assert_eq!(saves.answered("h", false, 1), Next::Failed);
        assert_eq!(saves.wanted("g"), Some(&true));
    }
}
