use rappel_linux::{PointerShape, Target};
use rappel_store::TabId;
use rappel_text::Error;
use rappel_ui::{Area, Fonts, Popup, TooltipView};
use rappel_vt::Link;

use crate::tab;

#[derive(Default)]
pub struct Linker {
    ctrl: bool,
    at: Option<((f64, f64), (i32, i32))>,
    tab: Option<TabId>,
    cell: Option<(u16, u16)>,
    hovered: Option<Link>,
    tooltip: TooltipView,
}

impl Linker {
    pub fn ctrl(&self) -> bool {
        self.ctrl
    }

    pub fn set_ctrl(&mut self, ctrl: bool) -> bool {
        std::mem::replace(&mut self.ctrl, ctrl) != ctrl
    }

    pub fn set_at(&mut self, at: Option<((f64, f64), (i32, i32))>) {
        self.at = at;
    }

    pub fn wanted(&self) -> Option<Option<(f64, f64)>> {
        let at = self.at.filter(|_| self.ctrl).map(|(logical, _)| logical);
        (at.is_some() || self.tab.is_some()).then_some(at)
    }

    pub fn tab(&self) -> Option<TabId> {
        self.tab
    }

    pub fn set_hovered(
        &mut self,
        tab: Option<TabId>,
        cell: Option<(u16, u16)>,
        link: Option<Link>,
    ) -> bool {
        let changed = self.hovered != link || (link.is_some() && self.cell != cell);
        self.tab = tab;
        self.cell = cell;
        self.hovered = link;
        changed
    }

    pub fn hovered(&self) -> Option<&Link> {
        self.hovered.as_ref()
    }

    pub fn shape(&self, shape: PointerShape) -> PointerShape {
        match self.hovered {
            Some(_) => PointerShape::Hand,
            None => shape,
        }
    }

    pub fn popup(
        &mut self,
        fonts: &mut Fonts,
        scale: f64,
        bounds: Area,
    ) -> Result<Option<Popup<'_>>, Error> {
        let (Some(link), Some((_, at))) = (&self.hovered, self.at) else {
            return Ok(None);
        };
        if !link.declared {
            return Ok(None);
        }
        self.tooltip.show(&link.uri, at);
        self.tooltip.popup(fonts, scale, bounds).map(Some)
    }
}

pub fn target(uri: &str, hostname: &str) -> Option<Target> {
    let (scheme, rest) = uri.split_once(':')?;
    match scheme.to_ascii_lowercase().as_str() {
        "http" | "https" | "ftp" => {
            let authority = rest.strip_prefix("//").unwrap_or(rest);
            let end = authority.find(['/', '?', '#']).unwrap_or(authority.len());
            (!authority[..end].contains('@')).then(|| Target::Uri(uri.to_owned()))
        }
        "mailto" => Some(Target::Uri(uri.to_owned())),
        "file" => {
            let (host, path) = rappel_vt::file_uri(uri.as_bytes())?;
            tab::is_local(&host, hostname).then_some(Target::File(path))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use rappel_vt::PointerName;

    use super::*;

    // Exercises the links that rappel opens: web, ftp and mail links, and
    // file links of this machine, whatever the case of their scheme, but no
    // web link with a user name before its host, which could hide the
    // host from the reader.
    // Simulates links of every allowed scheme, a file on another host, a
    // link with a user name, and schemes that rappel does not open.
    #[test]
    fn opens_only_the_allowed_links() {
        let uri = |uri: &str| Some(Target::Uri(uri.to_owned()));
        assert_eq!(target("https://gnome.org", "box"), uri("https://gnome.org"));
        assert_eq!(target("HTTP://gnome.org", "box"), uri("HTTP://gnome.org"));
        assert_eq!(target("ftp://x.org/f", "box"), uri("ftp://x.org/f"));
        assert_eq!(target("mailto:a@b.c", "box"), uri("mailto:a@b.c"));
        assert_eq!(target("https://x.org/a@b", "box"), uri("https://x.org/a@b"));
        // A user name or a password before the host keeps the link closed.
        assert_eq!(target("https://good.org:pad@evil.org/", "box"), None);
        assert_eq!(target("ftp://user@x.org/f", "box"), None);
        // A file link of this machine opens its path, decoded; one of
        // another host does not open.
        let file = Some(Target::File(PathBuf::from("/tmp/a b")));
        assert_eq!(target("file:///tmp/a%20b", "box"), file);
        assert_eq!(target("file://box/tmp/a%20b", "box"), file);
        assert_eq!(target("file://localhost/tmp/a%20b", "box"), file);
        assert_eq!(target("file://other/tmp/a", "box"), None);
        // Other schemes, and text without a scheme, do not open.
        for refused in ["javascript:alert(1)", "ssh://x", "data:,x", "gnome.org", ""] {
            assert_eq!(target(refused, "box"), None, "{refused}");
        }
    }

    // Exercises the hover: the terminal is asked about the pointer only
    // while Ctrl is held, and once more after it is let go, to clear the
    // link; the pointer turns into a hand over a link, and a move to
    // another place of the same link counts as a change.
    // Simulates the pointer over the terminal, Ctrl pressed, a link found,
    // the pointer moved to a link of the same URI, then Ctrl let go.
    #[test]
    fn asks_about_the_pointer_while_ctrl_is_held() {
        let mut linker = Linker::default();
        let tab = Some(TabId::new());
        linker.set_at(Some(((10.0, 20.0), (10, 20))));
        // Without Ctrl nothing is asked.
        assert_eq!(linker.wanted(), None);
        // With Ctrl the place of the pointer is asked about.
        assert!(linker.set_ctrl(true));
        assert!(!linker.set_ctrl(true));
        assert_eq!(linker.wanted(), Some(Some((10.0, 20.0))));
        let link = Link {
            uri: "https://gnome.org".to_owned(),
            declared: true,
        };
        assert!(linker.set_hovered(tab, Some((0, 1)), Some(link.clone())));
        assert!(!linker.set_hovered(tab, Some((0, 1)), Some(link.clone())));
        assert!(linker.set_hovered(tab, Some((1, 1)), Some(link)));
        assert_eq!(linker.shape(PointerShape::Text), PointerShape::Hand);
        // The hand shows over a shape that a program set too.
        let wait = PointerShape::Named(PointerName::Wait);
        assert_eq!(linker.shape(wait), PointerShape::Hand);
        // Once Ctrl is let go, the terminal is told that nothing is
        // hovered, once.
        linker.set_ctrl(false);
        assert_eq!(linker.wanted(), Some(None));
        assert!(linker.set_hovered(None, None, None));
        assert_eq!(linker.wanted(), None);
        assert_eq!(linker.shape(PointerShape::Text), PointerShape::Text);
        assert_eq!(linker.shape(wait), wait);
    }
}
