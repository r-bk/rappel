use std::{cmp::Reverse, path::Path};

use rappel_linux::Scopes;
use rappel_store::TabId;
use rappel_ui::{Area, Mark, Theme};
use rappel_vt::Colors;

use crate::{
    Error,
    io::Grid,
    layout::{Direction, Layout},
    marks,
    pane::{Launch, Pane},
};

const UNTITLED: &str = "Terminal";
const LOCALHOST: &str = "localhost";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Owner {
    pub tab: TabId,
    pub pane: u32,
}

pub struct Tab {
    pub id: TabId,
    pub name: Option<String>,
    pub panes: Vec<Pane>,
    pub layout: Layout,
    pub focused: usize,
}

impl Tab {
    pub fn start(
        start: (Grid, Option<&Path>, Launch<'_>),
        colors: Colors,
        theme: &Theme,
        focused: bool,
        scopes: &Scopes,
        waker: impl Fn() + Send + 'static,
    ) -> Result<Tab, Error> {
        Ok(Tab {
            id: TabId::new(),
            name: None,
            panes: vec![Pane::start(start, colors, theme, focused, scopes, waker)?],
            layout: Layout::Pane(0),
            focused: 0,
        })
    }

    pub fn pane(&self) -> &Pane {
        &self.panes[self.focused]
    }

    pub fn pane_mut(&mut self) -> &mut Pane {
        &mut self.panes[self.focused]
    }

    pub fn label(&self) -> &str {
        label(self.name.as_deref().or(self.pane().title.as_deref()))
    }

    pub fn owner(&self, pane: usize) -> Owner {
        Owner {
            tab: self.id,
            pane: self.panes[pane].pid,
        }
    }

    pub fn neediest_pane(&self) -> Option<u32> {
        let urgencies: Vec<u8> = self
            .panes
            .iter()
            .map(|pane| pane.marks.mark().urgency())
            .collect();
        neediest(&urgencies, self.focused).map(|at| self.panes[at].pid)
    }

    pub fn mark(&self) -> Mark {
        let others = self.panes.iter().enumerate();
        let others = others.filter(|&(at, _)| at != self.focused);
        let panes = std::iter::once(self.pane()).chain(others.map(|(_, pane)| pane));
        marks::gather(panes.map(|pane| pane.marks.mark()))
    }

    pub fn split(&mut self, direction: Direction, pane: Pane) {
        let new = self.panes.len();
        self.panes.push(pane);
        self.layout.split(self.focused, new, direction);
        self.focused = new;
    }

    pub fn remove(&mut self, at: usize) -> bool {
        if !self.cut(at) {
            return false;
        }
        drop(self.panes.remove(at));
        true
    }

    pub fn cut(&mut self, at: usize) -> bool {
        let Some(heir) = self.layout.remove(at) else {
            return false;
        };
        self.focused = match self.focused {
            focused if focused == at => heir,
            focused if focused > at => focused - 1,
            focused => focused,
        };
        true
    }

    pub fn focus(&mut self, pane: usize, focused: bool, visible: bool) -> bool {
        if pane == self.focused || pane >= self.panes.len() {
            return false;
        }
        self.focused = pane;
        self.show(focused, visible);
        true
    }

    pub fn pointed(&self, pid: Option<u32>) -> usize {
        pid.and_then(|pid| self.panes.iter().position(|pane| pane.pid == pid))
            .unwrap_or(self.focused)
    }

    pub fn hide(&mut self) {
        for pane in &mut self.panes {
            pane.hide();
        }
    }

    pub fn show(&mut self, focused: bool, visible: bool) {
        let at = self.focused;
        for (index, pane) in self.panes.iter_mut().enumerate() {
            pane.show(focused && index == at, visible);
        }
    }

    pub fn areas(&self, grid: Area, line: u32, panes: &mut Vec<Area>, lines: &mut Vec<Area>) {
        panes.clear();
        panes.resize(self.panes.len(), Area::default());
        lines.clear();
        self.layout.areas(grid, line, panes, lines);
    }

    pub fn place(&self, grid: Area, line: u32) -> Area {
        self.area(self.focused, grid, line)
    }

    pub fn area(&self, pane: usize, grid: Area, line: u32) -> Area {
        self.layout.area(pane, grid, line).unwrap_or(grid)
    }

    pub fn rename(&mut self, name: &str) {
        self.name = given(name);
    }
}

fn label(title: Option<&str>) -> &str {
    title.filter(|title| !title.is_empty()).unwrap_or(UNTITLED)
}

fn given(name: &str) -> Option<String> {
    (!name.trim().is_empty()).then(|| name.to_owned())
}

pub fn is_local(host: &str, hostname: &str) -> bool {
    host.is_empty() || host == LOCALHOST || host == hostname
}

pub fn hostname() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|name| name.trim().to_owned())
        .unwrap_or_default()
}

pub fn after_removal(active: usize, removed: usize, left: usize) -> usize {
    if removed < active {
        active - 1
    } else {
        active.min(left.saturating_sub(1))
    }
}

pub fn neighbor(active: usize, count: usize, forward: bool) -> usize {
    match (forward, active) {
        (true, _) if active + 1 >= count => 0,
        (true, _) => active + 1,
        (false, 0) => count.saturating_sub(1),
        (false, _) => active - 1,
    }
}

pub fn moved(active: usize, count: usize, right: bool) -> Option<usize> {
    if right {
        (active + 1 < count).then_some(active + 1)
    } else {
        active.checked_sub(1)
    }
}

pub fn reordered(active: usize, from: usize, to: usize) -> usize {
    if active == from {
        to
    } else if from < active && active <= to {
        active - 1
    } else if to <= active && active < from {
        active + 1
    } else {
        active
    }
}

pub fn next_needing(urgencies: &[u8], current: usize) -> Option<usize> {
    let mut needing: Vec<usize> = (0..urgencies.len())
        .filter(|&at| urgencies[at] > 0)
        .collect();
    needing.sort_by_key(|&at| Reverse(urgencies[at]));
    let next = needing
        .iter()
        .position(|&at| at == current)
        .map_or(0, |at| at + 1);
    needing.get(next % needing.len().max(1)).copied()
}

fn neediest(urgencies: &[u8], focused: usize) -> Option<usize> {
    (0..urgencies.len())
        .filter(|&at| urgencies[at] > 0)
        .min_by_key(|&at| (Reverse(urgencies[at]), at != focused, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the tab that next-tab-that-needs-you goes to: the most
    // urgent first, then the tabs of the same urgency in their order,
    // the first after the current tab in that list and from its start
    // again past its end, the most urgent when the current tab needs
    // nothing, and none when no tab needs the user.
    // Simulates five tabs: two that rang the bell, one that waits on a
    // permission and one that failed, pressed from several tabs.
    #[test]
    fn goes_through_the_tabs_that_need_the_user() {
        // The order is the error of 4, the block of 1, then the bells of
        // 0 and 3.
        let urgencies = [2, 3, 0, 2, 4];
        // From a tab that needs nothing, the most urgent.
        assert_eq!(next_needing(&urgencies, 2), Some(4));
        // From each tab in the list, the next one, and past the end the
        // first again.
        assert_eq!(next_needing(&urgencies, 4), Some(1));
        assert_eq!(next_needing(&urgencies, 1), Some(0));
        assert_eq!(next_needing(&urgencies, 0), Some(3));
        assert_eq!(next_needing(&urgencies, 3), Some(4));
        // No tab needs the user.
        assert_eq!(next_needing(&[0, 0], 0), None);
    }

    // Exercises the pane that next-tab-that-needs-you focuses: the most
    // urgent, the focused one among those as urgent, else the first.
    // Simulates a tab of three panes with several marks.
    #[test]
    fn focuses_the_pane_that_needs_the_user_most() {
        // The most urgent wins over the focused one.
        assert_eq!(neediest(&[2, 4, 0], 2), Some(1));
        // Among the panes as urgent, the focused one, else the first.
        assert_eq!(neediest(&[3, 3, 3], 2), Some(2));
        assert_eq!(neediest(&[0, 3, 3], 0), Some(1));
        // No pane needs the user.
        assert_eq!(neediest(&[0, 0, 0], 1), None);
    }

    // Exercises the focus of a tab whose panes leave its splits.
    // Simulates a restored tab of three panes, the second focused, whose
    // panes fail to start one after the other, as a pane that cannot
    // start leaves the splits before the panes after it start.
    #[test]
    fn moves_the_focus_when_a_pane_leaves_the_splits() {
        let split = |first, second| Layout::Split {
            direction: Direction::Right,
            share: 0.5,
            first: Box::new(first),
            second: Box::new(second),
        };
        let mut tab = Tab {
            id: TabId::new(),
            name: None,
            panes: Vec::new(),
            layout: split(Layout::Pane(0), split(Layout::Pane(1), Layout::Pane(2))),
            focused: 1,
        };
        // A pane before the focused one moves the focus a place back.
        assert!(tab.cut(0));
        assert_eq!(tab.focused, 0);
        // The focused pane gives the focus to the pane that takes its room.
        assert!(tab.cut(0));
        assert_eq!((tab.layout.clone(), tab.focused), (Layout::Pane(0), 0));
        // The last pane cannot leave.
        assert!(!tab.cut(0));
    }

    // Exercises which tab shows after a tab goes.
    // Simulates closing a tab left of the active one, the active one in
    // the middle, the active one at the end, and one right of it.
    #[test]
    fn shows_the_tab_that_takes_the_place_of_the_closed_one() {
        // Closing a tab on its left moves the active tab one place left.
        assert_eq!(after_removal(2, 0, 3), 1);
        // Closing the active tab shows the one that takes its place, or
        // the one on its left when it was the last.
        assert_eq!(after_removal(1, 1, 2), 1);
        assert_eq!(after_removal(2, 2, 2), 1);
        // Closing a tab on its right changes nothing.
        assert_eq!(after_removal(0, 2, 3), 0);
    }

    // Exercises switching and moving tabs with the keys.
    // Simulates Ctrl+Page Up and Down at both ends of three tabs, and
    // Ctrl+Shift+Page Up and Down there.
    #[test]
    fn switches_around_the_ends_and_moves_up_to_them() {
        // Switching goes around the ends, as Guake's keys do.
        assert_eq!(neighbor(2, 3, true), 0);
        assert_eq!(neighbor(0, 3, false), 2);
        assert_eq!(neighbor(1, 3, true), 2);
        // Moving stops at the ends.
        assert_eq!(moved(2, 3, true), None);
        assert_eq!(moved(0, 3, false), None);
        assert_eq!(moved(1, 3, false), Some(0));
    }

    // Exercises which tab shows after a drag reorders the tabs.
    // Simulates the shown tab dropped elsewhere, and another tab dropped
    // past the shown one from either side, and on the same side.
    #[test]
    fn keeps_the_shown_tab_through_a_reorder() {
        // The dropped tab, when it shows, goes where it was dropped.
        assert_eq!(reordered(1, 1, 3), 3);
        // A tab moved past the shown one moves it a place the other way.
        assert_eq!(reordered(2, 0, 3), 1);
        assert_eq!(reordered(1, 3, 0), 2);
        // A tab moved on one side of it leaves it alone.
        assert_eq!(reordered(0, 1, 3), 0);
    }

    // Exercises the label of a tab in the bar and the list.
    // Simulates a tab whose program set no title, one that set an empty
    // title, as OSC 2 without text does, and one that set a title.
    #[test]
    fn calls_a_tab_without_a_title_terminal() {
        assert_eq!(label(None), "Terminal");
        assert_eq!(label(Some("")), "Terminal");
        assert_eq!(label(Some("vim")), "vim");
    }

    // Exercises the name that the user gives a tab.
    // Simulates a name, an empty one and one of spaces.
    #[test]
    fn keeps_a_name_unless_it_is_blank() {
        assert_eq!(given("logs"), Some("logs".to_owned()));
        assert_eq!(given(" logs "), Some(" logs ".to_owned()));
        assert_eq!(given(""), None);
        assert_eq!(given("   "), None);
    }

    // Exercises which hosts of OSC 7 count as this machine.
    // Simulates a shell that names no host, localhost, this machine, and
    // another machine over ssh.
    #[test]
    fn takes_working_directories_from_this_machine_only() {
        assert!(is_local("", "box"));
        assert!(is_local("localhost", "box"));
        assert!(is_local("box", "box"));
        assert!(!is_local("server", "box"));
    }
}
