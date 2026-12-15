use rappel_store::TabId;
use rappel_ui::{SearchButton, SearchColors, SearchToggle, SearchView};
use rappel_vt::{Query, SearchState, Terminal};

use crate::{bindings::SearchKey, tab::Tab};

pub struct Finder {
    pub view: SearchView,
    tab: Option<TabId>,
    running: bool,
}

impl Finder {
    pub fn new(colors: SearchColors) -> Finder {
        Finder {
            view: SearchView::new(colors),
            tab: None,
            running: false,
        }
    }

    pub fn is_open(&self) -> bool {
        self.tab.is_some()
    }

    pub fn tab(&self) -> Option<TabId> {
        self.tab
    }

    pub fn running(&self) -> bool {
        self.running
    }

    pub fn open(&mut self, tab: &Tab) {
        self.tab = Some(tab.id);
        self.view.open();
    }

    pub fn close(&mut self, tabs: &[Tab]) -> bool {
        let Some(id) = self.tab.take() else {
            return false;
        };
        if let Some(tab) = tabs.iter().find(|tab| tab.id == id) {
            tab.pane().io.update(|terminal, _| {
                terminal.move_copy_cursor_to_match();
                terminal.end_search();
            });
        }
        self.running = false;
        self.view.set_state(SearchState::Idle);
        true
    }

    pub fn key(&mut self, key: SearchKey, text: &str, tabs: &[Tab]) {
        match key {
            SearchKey::Close => {
                self.close(tabs);
            }
            SearchKey::Older => self.step_to(true, tabs),
            SearchKey::Newer => self.step_to(false, tabs),
            SearchKey::Toggle(toggle) => self.toggle(toggle, tabs),
            SearchKey::Erase => {
                if self.view.pop() {
                    self.search(tabs);
                }
            }
            SearchKey::Type => self.type_text(text, tabs),
        }
    }

    pub fn type_text(&mut self, text: &str, tabs: &[Tab]) {
        if self.view.push(&first_line(text)) {
            self.search(tabs);
        }
    }

    pub fn press(&mut self, button: SearchButton, tabs: &[Tab]) {
        match button {
            SearchButton::Toggle(toggle) => self.toggle(toggle, tabs),
            SearchButton::Older => self.step_to(true, tabs),
            SearchButton::Newer => self.step_to(false, tabs),
        }
    }

    fn toggle(&mut self, toggle: SearchToggle, tabs: &[Tab]) {
        self.view.toggle(toggle);
        self.search(tabs);
    }

    pub fn step(&mut self, tabs: &[Tab]) -> bool {
        if !self.running {
            return false;
        }
        let state = self.update(tabs, |terminal| terminal.continue_search());
        self.show(state);
        true
    }

    fn search(&mut self, tabs: &[Tab]) {
        let text = self.view.text();
        let query = (!text.is_empty()).then(|| Query::new(text, self.view.options()));
        let state = match query {
            Some(Some(query)) => self.update(tabs, |terminal| terminal.search(query)),
            Some(None) | None => {
                self.update(tabs, |terminal| {
                    terminal.end_search();
                    SearchState::Idle
                });
                match query {
                    Some(None) => SearchState::Invalid,
                    _ => SearchState::Idle,
                }
            }
        };
        self.show(state);
    }

    fn step_to(&mut self, older: bool, tabs: &[Tab]) {
        let step = |terminal: &mut Terminal| match older {
            true => terminal.search_older(),
            false => terminal.search_newer(),
        };
        match self.update(tabs, step) {
            SearchState::Idle if !self.view.text().is_empty() => {
                self.search(tabs);
                if !older && self.running {
                    let state = self.update(tabs, step);
                    self.show(state);
                }
            }
            SearchState::Idle => {}
            state => self.show(state),
        }
    }

    fn show(&mut self, state: SearchState) {
        self.running = state == SearchState::Searching;
        self.view.set_state(state);
    }

    fn update(
        &self,
        tabs: &[Tab],
        search: impl FnOnce(&mut Terminal) -> SearchState,
    ) -> SearchState {
        let tab = self.tab.and_then(|id| tabs.iter().find(|tab| tab.id == id));
        tab.and_then(|tab| tab.pane().io.update(|terminal, _| search(terminal)))
            .unwrap_or(SearchState::Idle)
    }
}

fn first_line(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    line.chars().filter(|c| !c.is_control()).collect()
}

#[cfg(test)]
mod tests {
    use super::first_line;

    // Exercises the text that a paste puts into the search field.
    // Simulates a paste of several lines, one with a tab and an escape in
    // it, and one that ends in CR LF.
    #[test]
    fn takes_the_first_line_of_a_paste_without_controls() {
        assert_eq!(first_line("one\ntwo"), "one");
        assert_eq!(first_line("a\tb\u{1b}c\r\nd"), "abc");
        assert_eq!(first_line("\nsecond"), "");
        assert_eq!(first_line(""), "");
    }
}
