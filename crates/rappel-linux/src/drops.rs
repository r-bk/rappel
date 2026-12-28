use smithay_client_toolkit::{
    data_device_manager::{ReadPipe, data_offer::DragOffer},
    reexports::client::protocol::wl_data_device_manager::DndAction,
};

use crate::clipboard;

const URI_LIST: &str = "text/uri-list";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dropped {
    Uris(Vec<String>),
    Text(String),
}

impl Dropped {
    pub(crate) fn read(mime: &str, text: String) -> Dropped {
        if mime != URI_LIST {
            return Dropped::Text(text);
        }
        Dropped::Uris(
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .map(str::to_owned)
                .collect(),
        )
    }
}

pub(crate) fn preferred(offered: &[String]) -> Option<&'static str> {
    if offered.iter().any(|offer| offer == URI_LIST) {
        return Some(URI_LIST);
    }
    clipboard::preferred(offered)
}

pub(crate) struct Taken(DragOffer);

impl Taken {
    pub(crate) fn new(offer: DragOffer) -> Taken {
        Taken(offer)
    }

    pub(crate) fn receive(&self, mime: &str) -> std::io::Result<ReadPipe> {
        self.0.receive(mime.to_owned())
    }

    pub(crate) fn finish(&self) {
        if self.0.selected_action == DndAction::Copy {
            self.0.finish();
        }
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        self.0.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the choice of a type to take from a drag.
    // Simulates a file manager, which offers the files as URIs and as text,
    // an editor, which offers only text, and an image editor, which offers
    // neither.
    #[test]
    fn prefers_the_uris_of_a_drag() {
        let offer = |types: &[&str]| types.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        // The URIs win over the text, wherever they are offered.
        let files = offer(&["text/plain;charset=utf-8", "text/uri-list"]);
        assert_eq!(preferred(&files), Some("text/uri-list"));
        // Without URIs the text goes, by the order of a paste.
        let text = offer(&["text/plain", "UTF8_STRING"]);
        assert_eq!(preferred(&text), Some("UTF8_STRING"));
        // Neither, no drop.
        assert_eq!(preferred(&offer(&["image/png"])), None);
    }

    // Exercises reading what a drop brings.
    // Simulates a list of URIs with a comment, an empty line and both kinds
    // of line ends, and text that looks like such a list.
    #[test]
    fn reads_the_uris_of_a_list() {
        let list = "# two files\r\nfile:///tmp/a%20b\r\n\r\nfile:///tmp/c\n";
        // The comment, the empty line and the line ends go.
        let uris = ["file:///tmp/a%20b", "file:///tmp/c"].map(str::to_owned);
        assert_eq!(
            Dropped::read(URI_LIST, list.to_owned()),
            Dropped::Uris(uris.to_vec())
        );
        // Text stays as it is.
        assert_eq!(
            Dropped::read("text/plain", list.to_owned()),
            Dropped::Text(list.to_owned())
        );
    }
}
