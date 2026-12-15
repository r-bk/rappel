use crate::{
    bidi::{self, Bidi, MAX_PARAGRAPH_ROWS},
    cell::{Attrs, Cell, CellWidth, Color, Style, Underline},
    charset::Charset,
    cluster::{self, Chars, Class, Clusters, MAX_CLUSTER_CHARS},
    colors::{ColorScheme, Colors},
    command::{self, CommandEnd, CommandOutcome, CommandState, Place, RowMarks},
    copy::{self, CopyMode, CopyMove},
    event::{CopyTarget, Event},
    graphics::{At, DecodedImage, Graphics, Inline, PendingImage},
    grid::{Grid, Row, split_wide},
    keys::{self, FlagStack, Key, KeyEvent, KeyModes, KeypadKey},
    links::{self, Links, PickText},
    mouse::{Mouse, MouseEvent, Tracking},
    osc,
    parser::{Actions, Params, Parser, StringKind},
    paste,
    pointer::{PointerName, PointerStack},
    reflow::{Point, reflow},
    scrollback::Scrollback,
    search::{Match, Query, Search, SearchState, Seen, Text},
    selection::{Lines, Pos, Selection, SelectionKind},
    snapshot::{CursorBlink, CursorShape, Marks, Snapshot, SnapshotCursor},
    status::{self, Records},
    terminfo,
};
use std::{
    collections::HashMap,
    fmt::{self, Write},
    ops::Range,
};

const MIN_COLS: usize = 2;
const TAB_WIDTH: usize = 8;
const RESUME_EVENTS: usize = 16;
const ALTERNATE_FIRST_ID: u64 = 1 << 63;
const ROW_PARTS: i128 = 1 << 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub uri: String,
    pub declared: bool,
}

#[derive(Clone, Copy)]
enum Hovered {
    Declared(u16),
    Found(Match),
}

pub struct Terminal {
    parser: Parser,
    state: State,
}

impl Terminal {
    pub fn new(cols: u16, rows: u16) -> Terminal {
        Terminal {
            parser: Parser::new(),
            state: State::new(usize::from(cols).max(MIN_COLS), usize::from(rows).max(1)),
        }
    }

    pub fn cols(&self) -> u16 {
        to_u16(self.state.cols)
    }

    pub fn rows(&self) -> u16 {
        to_u16(self.state.rows)
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        let cols = usize::from(cols).max(MIN_COLS);
        let rows = usize::from(rows).max(1);
        self.state.resize(cols, rows);
    }

    pub fn advance(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.state, bytes);
        self.state.check_selection();
    }

    pub fn snapshot(&mut self, snap: &mut Snapshot) {
        self.state.snapshot(snap);
    }

    pub fn take_replies(&mut self, out: &mut Vec<u8>) {
        let state = &mut self.state;
        let end = state
            .graphics
            .held()
            .map_or(state.replies.len(), |held| held.min(state.replies.len()));
        out.extend_from_slice(&state.replies.as_bytes()[..end]);
        state.replies.drain(..end);
        state.graphics.taken(end);
    }

    pub fn take_pending_images(&mut self, out: &mut Vec<PendingImage>) {
        self.state.graphics.take_pending(out);
    }

    pub fn has_pending_images(&self) -> bool {
        self.state.graphics.has_pending()
    }

    pub fn put_decoded_image(&mut self, image: DecodedImage) {
        self.state.graphics.decoded(image, &mut self.state.replies);
    }

    pub fn take_events(&mut self, out: &mut Vec<Event>) {
        out.append(&mut self.state.events);
    }

    pub fn has_events(&self) -> bool {
        !self.state.events.is_empty()
    }

    pub fn has_running_status(&self) -> bool {
        self.state.statuses.has_running()
    }

    pub fn end_running_status(&mut self) {
        self.state.statuses.end_running();
        self.state.status_changed();
    }

    pub fn command(&self) -> CommandState {
        self.state.command
    }

    pub fn encode_key(&self, event: &KeyEvent, out: &mut Vec<u8>) {
        let start = out.len();
        let flags = self.state.kitty().current();
        let swapped = self.state.swapped(event.key).map(|key| KeyEvent {
            key,
            ..event.clone()
        });
        let event = swapped.as_ref().unwrap_or(event);
        keys::encode(event, &self.state.keys, flags, out);
        if self.state.modes.newline {
            add_line_feeds(out, start);
        }
    }

    pub fn encode_paste(&self, text: &str, out: &mut Vec<u8>) {
        paste::encode(text, self.state.modes.bracketed_paste, out);
    }

    pub fn encode_mouse(&mut self, event: &MouseEvent, out: &mut Vec<u8>) {
        let event = MouseEvent {
            row: event.row.min(self.rows() - 1),
            col: event.col.min(self.cols() - 1),
            ..*event
        };
        self.state.mouse.encode(&event, out);
    }

    pub fn mouse_tracking(&self) -> bool {
        self.state.mouse.tracking != Tracking::Off
    }

    pub fn synchronized_output(&self) -> bool {
        self.state.modes.synchronized
    }

    pub fn bracketed_paste(&self) -> bool {
        self.state.modes.bracketed_paste
    }

    pub fn alternate_screen(&self) -> bool {
        self.state.alternate_active
    }

    pub fn alternate_scroll(&self) -> bool {
        self.state.modes.alternate_scroll
    }

    pub fn pointer_shape(&self) -> Option<PointerName> {
        self.state.pointers().current()
    }

    pub fn set_focus(&mut self, focused: bool) {
        if self.state.focused != focused {
            self.state.focused = focused;
            if self.state.modes.focus_events {
                self.state.report_focus();
            }
        }
    }

    pub fn set_colors(&mut self, colors: Colors) {
        let old = self.state.colors.replace(colors);
        if self.state.modes.report_scheme && old.map(|c| c.scheme) != Some(colors.scheme) {
            self.state.report_scheme();
        }
    }

    pub fn set_cell_size(&mut self, width: u16, height: u16) {
        self.state.cell = (width > 0 && height > 0).then_some((width, height));
    }

    pub fn set_resume_reports(&mut self, on: bool) {
        self.state.resume_reports = on;
        if !on {
            self.state
                .events
                .retain(|event| !matches!(event, Event::Resume(_)));
        }
    }

    pub fn set_scrollback_limit(&mut self, bytes: usize) {
        self.state.scrollback.set_limit(bytes);
        self.state.collect_clusters();
        self.state.clamp_view();
        self.state.check_selection();
    }

    pub fn view_offset(&self) -> usize {
        self.state.view
    }

    pub fn view_fraction(&self) -> f32 {
        self.state.fraction()
    }

    pub fn scroll_view_up(&mut self, rows: usize) {
        if !self.state.alternate_active {
            self.state.view = self.state.view.saturating_add(rows);
            self.state.clamp_view();
        }
    }

    pub fn scroll_view_down(&mut self, rows: usize) {
        self.state.view = self.state.view.saturating_sub(rows);
        if self.state.view == 0 {
            self.state.fraction = 0;
        }
    }

    pub fn scroll_view_by(&mut self, rows: f64) {
        if !self.state.alternate_active {
            self.state.scroll_view_by(rows);
        }
    }

    pub fn scroll_view_to_bottom(&mut self) {
        self.state.set_view(0);
    }

    pub fn scroll_view_to_previous_prompt(&mut self) {
        self.state.scroll_to_prompt(false);
    }

    pub fn scroll_view_to_next_prompt(&mut self) {
        self.state.scroll_to_prompt(true);
    }

    pub fn select(&mut self, row: u16, col: u16, kind: SelectionKind) {
        let pos = self.state.view_pos(row, col);
        self.state.set_selection(kind, pos, pos);
    }

    pub fn extend_selection(&mut self, row: u16, col: u16) {
        if let Some(selection) = &self.state.selection {
            let (kind, anchor) = (selection.kind, selection.anchor);
            let pos = self.state.view_pos(row, col);
            self.state.set_selection(kind, anchor, pos);
        }
    }

    pub fn clear_selection(&mut self) {
        self.state.selection = None;
    }

    pub fn has_selection(&self) -> bool {
        self.state.selection.is_some()
    }

    pub fn pick_texts(&mut self) -> Vec<PickText> {
        let mut text = std::mem::take(&mut self.state.text);
        let top = self.state.view_top();
        let shown = self.state.rows + usize::from(self.state.fraction > 0);
        let bottom = top + shown as u64 - 1;
        let found = links::pick(
            &self.state.lines(),
            &self.state.links,
            &mut text,
            (top, bottom),
        );
        self.state.text = text;
        found
    }

    pub fn last_output(&self) -> Option<String> {
        self.state.last_output()
    }

    pub fn start_copy_mode(&mut self) {
        let state = &mut self.state;
        let top = state.view_top();
        let line = state.screen_line() + state.cursor.row as u64;
        let shown = state.modes.cursor_visible && (top..top + state.rows as u64).contains(&line);
        let at = match shown {
            true => Pos {
                line,
                col: state.cursor.col,
            },
            false => Pos {
                line: top + state.rows as u64 - 1,
                col: 0,
            },
        };
        let at = state.lines().head(at);
        state.selection = None;
        state.copy = Some(CopyMode {
            at,
            bottom: state.view == 0,
        });
    }

    pub fn end_copy_mode(&mut self) {
        self.state.leave_copy();
    }

    pub fn in_copy_mode(&self) -> bool {
        self.state.copy.is_some()
    }

    pub fn move_copy_cursor(&mut self, motion: CopyMove) {
        let Some(at) = self.state.copy.map(|copy| copy.at) else {
            return;
        };
        let page = self.state.rows as u64;
        let to = copy::moved(&self.state.lines(), at, motion, page);
        self.state.set_copy_at(to);
    }

    pub fn toggle_copy_selection(&mut self, kind: SelectionKind) {
        let Some(at) = self.state.copy.map(|copy| copy.at) else {
            return;
        };
        match &self.state.selection {
            Some(selection) if selection.kind == kind => self.state.selection = None,
            Some(selection) => {
                let anchor = selection.anchor;
                self.state.set_selection(kind, anchor, at);
            }
            None => self.state.set_selection(kind, at, at),
        }
    }

    pub fn select_command_output(&mut self) -> bool {
        let Some(at) = self.state.copy.map(|copy| copy.at) else {
            return false;
        };
        let Some((start, last)) = self.state.output_around(at) else {
            return false;
        };
        self.state.set_selection(SelectionKind::Cells, start, start);
        self.state.set_copy_at(last);
        true
    }

    pub fn selection_text(&self) -> Option<String> {
        let selection = self.state.selection.as_ref()?;
        Some(self.state.lines().text(selection))
    }

    pub fn search(&mut self, query: Query) -> SearchState {
        let current = self.state.search.as_ref().and_then(Search::current);
        let mut search = Search::new(query);
        let origin = match current {
            Some(current) => current.start,
            None => self.state.view_end(),
        };
        search.start(true, origin, true);
        self.state.search = Some(search);
        SearchState::Searching
    }

    pub fn search_older(&mut self) -> SearchState {
        self.state.search_next(true)
    }

    pub fn search_newer(&mut self) -> SearchState {
        self.state.search_next(false)
    }

    pub fn continue_search(&mut self) -> SearchState {
        self.state.continue_search()
    }

    pub fn end_search(&mut self) {
        self.state.search = None;
    }

    pub fn move_copy_cursor_to_match(&mut self) {
        let current = self.state.search.as_ref().and_then(Search::current);
        if let Some(current) = current {
            self.state.set_copy_at(current.start);
        }
    }

    pub fn link_at(&mut self, row: u16, col: u16) -> Option<Link> {
        self.state.find_link(row, col).map(|(link, _)| link)
    }

    pub fn hover_link(&mut self, at: Option<(u16, u16)>) -> Option<Link> {
        self.state.hover = at;
        let (row, col) = at?;
        self.link_at(row, col)
    }
}

#[derive(Clone, Copy, Default)]
struct Cursor {
    row: usize,
    col: usize,
    wrap_next: bool,
    pen: Style,
    origin: bool,
    charsets: [Charset; 4],
    gl: usize,
    single: Option<usize>,
}

struct Modes {
    insert: bool,
    newline: bool,
    autowrap: bool,
    cursor_visible: bool,
    reverse_video: bool,
    grapheme: bool,
    report_scheme: bool,
    focus_events: bool,
    bracketed_paste: bool,
    synchronized: bool,
    column_switch: bool,
    swap_arrows: bool,
    alternate_scroll: bool,
}

impl Default for Modes {
    fn default() -> Self {
        Modes {
            insert: false,
            newline: false,
            autowrap: true,
            cursor_visible: true,
            reverse_video: false,
            grapheme: true,
            report_scheme: false,
            focus_events: false,
            bracketed_paste: false,
            synchronized: false,
            column_switch: false,
            swap_arrows: true,
            alternate_scroll: true,
        }
    }
}

#[derive(Default)]
struct SavedModes {
    dec: HashMap<u16, bool>,
    tracking: Tracking,
}

struct State {
    cols: usize,
    rows: usize,
    primary: Grid,
    alternate: Grid,
    alternate_active: bool,
    scrollback: Scrollback,
    clusters: Clusters,
    view: usize,
    fraction: u16,
    selection: Option<Selection>,
    search: Option<Search>,
    links: Links,
    hover: Option<(u16, u16)>,
    hovered_lines: Vec<u64>,
    hovered: Vec<Range<u16>>,
    text: Text,
    cursor: Cursor,
    saved: [Option<Cursor>; 2],
    top: usize,
    bottom: usize,
    tabs: Vec<bool>,
    modes: Modes,
    saved_modes: SavedModes,
    bidi: Bidi,
    shape: CursorShape,
    blink: CursorBlink,
    last_cell: Option<(usize, usize)>,
    last_simple: bool,
    last_char: Option<(char, usize)>,
    scratch: String,
    chars: Chars,
    replies: String,
    capability_query: Option<Vec<u8>>,
    events: Vec<Event>,
    statuses: Records,
    command: CommandState,
    copy: Option<CopyMode>,
    prompt_at: Option<Place>,
    open_prompt: Option<Place>,
    resume_reports: bool,
    colors: Option<Colors>,
    cell: Option<(u16, u16)>,
    graphics: Graphics,
    focused: bool,
    keys: KeyModes,
    kitty: [FlagStack; 2],
    pointers: [PointerStack; 2],
    mouse: Mouse,
}

impl State {
    fn new(cols: usize, rows: usize) -> State {
        State {
            cols,
            rows,
            primary: Grid::new(cols, rows, 0),
            alternate: Grid::new(cols, rows, ALTERNATE_FIRST_ID),
            alternate_active: false,
            scrollback: Scrollback::new(),
            clusters: Clusters::new(),
            view: 0,
            fraction: 0,
            selection: None,
            search: None,
            links: Links::new(),
            hover: None,
            hovered_lines: Vec::new(),
            hovered: Vec::new(),
            text: Text::default(),
            cursor: Cursor::default(),
            saved: [None; 2],
            top: 0,
            bottom: rows - 1,
            tabs: default_tabs(cols),
            modes: Modes::default(),
            saved_modes: SavedModes::default(),
            bidi: Bidi::default(),
            shape: CursorShape::default(),
            blink: CursorBlink::default(),
            last_cell: None,
            last_simple: false,
            last_char: None,
            scratch: String::new(),
            chars: Chars::new(),
            replies: String::new(),
            capability_query: None,
            events: Vec::new(),
            statuses: Records::default(),
            command: CommandState::default(),
            copy: None,
            prompt_at: None,
            open_prompt: None,
            resume_reports: false,
            colors: None,
            cell: None,
            graphics: Graphics::default(),
            focused: true,
            keys: KeyModes::default(),
            kitty: [FlagStack::default(); 2],
            pointers: [PointerStack::default(); 2],
            mouse: Mouse::default(),
        }
    }

    fn reply(&mut self, args: fmt::Arguments<'_>) {
        let _ = self.replies.write_fmt(args);
    }

    fn device_status(&mut self, code: u16) {
        match code {
            5 => self.reply(format_args!("\x1b[0n")),
            6 => {
                let (top, _) = self.origin_bounds();
                let row = self.cursor.row.saturating_sub(top) + 1;
                let col = self.cursor.col + 1;
                self.reply(format_args!("\x1b[{row};{col}R"));
            }
            _ => {}
        }
    }

    fn report_size(&mut self, params: &Params) {
        let Some((width, height)) = self.cell else {
            return;
        };
        let (width, height) = (usize::from(width), usize::from(height));
        match (params.get(0), params.len()) {
            (14, 1) => {
                let (width, height) = (width * self.cols, height * self.rows);
                self.reply(format_args!("\x1b[4;{height};{width}t"));
            }
            (16, 1) => self.reply(format_args!("\x1b[6;{height};{width}t")),
            _ => {}
        }
    }

    fn report_focus(&mut self) {
        let code = if self.focused { 'I' } else { 'O' };
        self.reply(format_args!("\x1b[{code}"));
    }

    fn report_scheme(&mut self) {
        if let Some(colors) = self.colors {
            let code = match colors.scheme {
                ColorScheme::Dark => 1,
                ColorScheme::Light => 2,
            };
            self.reply(format_args!("\x1b[?997;{code}n"));
        }
    }

    fn report_color(&mut self, code: u8, bell_terminated: bool) {
        let Some(colors) = self.colors else {
            return;
        };
        let color = if code == 10 {
            colors.foreground
        } else {
            colors.background
        };
        self.reply_color(format_args!("{code}"), color, bell_terminated);
    }

    fn report_palette(&mut self, pairs: &[u8], bell_terminated: bool) {
        let Some(colors) = self.colors else {
            return;
        };
        let mut parts = pairs.split(|&byte| byte == b';');
        while let (Some(index), Some(spec)) = (parts.next(), parts.next()) {
            let Some(index) = osc::number(index).and_then(|index| u8::try_from(index).ok()) else {
                return;
            };
            if spec == b"?" {
                let color = colors.indexed(index);
                self.reply_color(format_args!("4;{index}"), color, bell_terminated);
            }
        }
    }

    fn reply_color(&mut self, head: fmt::Arguments<'_>, [r, g, b]: [u8; 3], bell_terminated: bool) {
        let end = if bell_terminated { "\x07" } else { "\x1b\\" };
        self.reply(format_args!(
            "\x1b]{head};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}{end}"
        ));
    }

    fn report_mode(&mut self, private: bool, mode: u16) {
        let state = if private {
            self.dec_mode(mode)
        } else {
            self.ansi_mode(mode)
        };
        let value = match state {
            None => 0,
            Some(true) => 1,
            Some(false) => 2,
        };
        let prefix = if private { "?" } else { "" };
        self.reply(format_args!("\x1b[{prefix}{mode};{value}$y"));
    }

    fn ansi_mode(&self, mode: u16) -> Option<bool> {
        match mode {
            4 => Some(self.modes.insert),
            8 => Some(self.bidi.implicit),
            20 => Some(self.modes.newline),
            _ => None,
        }
    }

    fn dec_mode(&self, mode: u16) -> Option<bool> {
        Some(match mode {
            1 => self.keys.cursor,
            3 => false,
            5 => self.modes.reverse_video,
            6 => self.cursor.origin,
            7 => self.modes.autowrap,
            25 => self.modes.cursor_visible,
            40 => self.modes.column_switch,
            47 | 1047 | 1049 => self.alternate_active,
            66 => self.keys.keypad,
            1000 => self.mouse.tracking == Tracking::Click,
            1002 => self.mouse.tracking == Tracking::Drag,
            1003 => self.mouse.tracking == Tracking::Motion,
            1004 => self.modes.focus_events,
            1006 => self.mouse.sgr,
            1007 => self.modes.alternate_scroll,
            1035 => self.keys.numeric_keypad,
            1243 => self.modes.swap_arrows,
            2004 => self.modes.bracketed_paste,
            2026 => self.modes.synchronized,
            2027 => self.modes.grapheme,
            2031 => self.modes.report_scheme,
            _ => return None,
        })
    }

    fn set_title(&mut self, title: &[u8]) {
        self.push_event(Event::Title(printable(title)));
    }

    fn notify(&mut self, title: &[u8], body: &[u8]) {
        let (title, body) = (printable(title), printable(body));
        if title.is_empty() && body.is_empty() {
            return;
        }
        self.push_event(Event::Notify { title, body });
    }

    fn push_event(&mut self, event: Event) {
        self.events.retain(|older| !event.supersedes(older));
        let is_report = |older: &Event| matches!(older, Event::Resume(_));
        if is_report(&event)
            && self.events.iter().filter(|older| is_report(older)).count() >= RESUME_EVENTS
            && let Some(oldest) = self.events.iter().position(is_report)
        {
            self.events.remove(oldest);
        }
        self.events.push(event);
    }

    fn status_changed(&mut self) {
        if let Some(shown) = self.statuses.take_change() {
            self.push_event(Event::Status(shown));
        }
        if let Some(program) = self.statuses.take_program_change() {
            self.push_event(Event::Program(program));
        }
    }

    fn here(&self) -> Place {
        Place {
            alternate: self.alternate_active,
            line: self.screen_line() + self.cursor.row as u64,
        }
    }

    fn prompt_start(&mut self) {
        let (row, col) = (self.cursor.row, to_u16(self.cursor.col));
        let row = &mut self.grid().rows[row];
        row.marks.prompt = Some(col);
        if row.marks.failed {
            row.marks.failed = false;
            row.damaged = true;
        }
        self.end_command(command::UNKNOWN);
        self.prompt_at = Some(self.here());
        self.statuses.end_running();
        self.status_changed();
    }

    fn output_start(&mut self) {
        self.end_command(command::UNKNOWN);
        let (row, col) = (self.cursor.row, to_u16(self.cursor.col));
        self.grid().rows[row].marks.output = Some(col);
        self.command = CommandState {
            started: self.command.started + 1,
            end: None,
        };
        self.open_prompt = self.prompt_at.take();
    }

    fn end_command(&mut self, end: CommandEnd) {
        if !self.command.running() {
            return;
        }
        self.command.end = Some(end);
        if let Some(place) = self.open_prompt.take()
            && end.outcome == CommandOutcome::Failed
            && let Some(row) = self.row_at_mut(place)
            && row.marks.prompt.is_some()
        {
            row.marks.failed = true;
            row.damaged = true;
        }
    }

    fn row_at_mut(&mut self, place: Place) -> Option<&mut Row> {
        if place.alternate {
            return self
                .alternate
                .rows
                .get_mut(usize::try_from(place.line).ok()?);
        }
        let index = place.line.checked_sub(self.scrollback.evicted())?;
        let index = usize::try_from(index).ok()?;
        match index.checked_sub(self.scrollback.len()) {
            None => self.scrollback.rows_mut(index, index + 1).next(),
            Some(index) => self.primary.rows.get_mut(index),
        }
    }

    fn answer_status_query(&mut self, bell_terminated: bool) {
        let end = if bell_terminated { "\x07" } else { "\x1b\\" };
        self.reply(format_args!("{}{end}", status::ANSWER));
    }

    fn copy(&mut self, targets: &[u8], data: &[u8]) {
        if data == b"?" {
            return;
        }
        let Some(bytes) = osc::base64(data) else {
            return;
        };
        let text = String::from_utf8_lossy(&bytes);
        let clipboard = targets.is_empty() || targets.contains(&b'c');
        let primary = targets.iter().any(|&t| t == b'p' || t == b's');
        for (target, on) in [
            (CopyTarget::Clipboard, clipboard),
            (CopyTarget::Primary, primary),
        ] {
            if on {
                let text = text.clone().into_owned();
                self.push_event(Event::Copy { target, text });
            }
        }
    }

    fn terminal_parameters(&mut self, request: u16) {
        if request <= 1 {
            self.reply(format_args!("\x1b[{};1;1;128;128;1;0x", request + 2));
        }
    }

    fn kitty(&self) -> &FlagStack {
        &self.kitty[usize::from(self.alternate_active)]
    }

    fn kitty_mut(&mut self) -> &mut FlagStack {
        &mut self.kitty[usize::from(self.alternate_active)]
    }

    fn pointers(&self) -> &PointerStack {
        &self.pointers[usize::from(self.alternate_active)]
    }

    fn pointers_mut(&mut self) -> &mut PointerStack {
        &mut self.pointers[usize::from(self.alternate_active)]
    }

    fn pointer_shapes(&mut self, request: &[u8], bell_terminated: bool) {
        let (operation, names) = match request.split_first() {
            Some((&operation @ (b'=' | b'>' | b'<' | b'?'), names)) => (operation, names),
            _ => (b'=', request),
        };
        let mut list = names.split(|&byte| byte == b',');
        match operation {
            b'=' if names.is_empty() => self.pointers_mut().clear(),
            b'=' => {
                if let Some(name) = PointerName::parse(names) {
                    self.pointers_mut().set(name);
                }
            }
            b'>' => {
                for name in list.filter_map(PointerName::parse) {
                    self.pointers_mut().push(name);
                }
            }
            b'<' => self.pointers_mut().pop(),
            _ => {
                let current = self.pointers().current();
                self.reply(format_args!("\x1b]22;"));
                if let Some(first) = list.next() {
                    self.reply_pointer(first, current);
                }
                for name in list {
                    self.reply(format_args!(","));
                    self.reply_pointer(name, current);
                }
                let end = if bell_terminated { "\x07" } else { "\x1b\\" };
                self.reply(format_args!("{end}"));
            }
        }
    }

    fn reply_pointer(&mut self, name: &[u8], current: Option<PointerName>) {
        let answer = match name {
            b"__current__" => current.map_or("0", PointerName::name),
            b"__default__" => PointerName::Text.name(),
            b"__grabbed__" => PointerName::Default.name(),
            _ if PointerName::parse(name).is_some() => "1",
            _ => "0",
        };
        self.reply(format_args!("{answer}"));
    }

    fn grid(&mut self) -> &mut Grid {
        if self.alternate_active {
            &mut self.alternate
        } else {
            &mut self.primary
        }
    }

    fn grid_and_clusters(&mut self) -> (&mut Grid, &mut Clusters) {
        let grid = if self.alternate_active {
            &mut self.alternate
        } else {
            &mut self.primary
        };
        (grid, &mut self.clusters)
    }

    fn active(&self) -> &Grid {
        if self.alternate_active {
            &self.alternate
        } else {
            &self.primary
        }
    }

    fn lines(&self) -> Lines<'_> {
        let history = (!self.alternate_active).then_some(&self.scrollback);
        Lines {
            history,
            clusters: &self.clusters,
            screen: &self.active().rows,
            first: history.map_or(0, Scrollback::evicted),
            cols: self.cols,
        }
    }

    fn screen_line(&self) -> u64 {
        if self.alternate_active {
            0
        } else {
            self.scrollback.evicted() + self.scrollback.len() as u64
        }
    }

    fn swapped(&self, key: Key) -> Option<Key> {
        let swapped = match key {
            Key::Left => Key::Right,
            Key::Right => Key::Left,
            Key::Keypad(KeypadKey::Left) => Key::Keypad(KeypadKey::Right),
            Key::Keypad(KeypadKey::Right) => Key::Keypad(KeypadKey::Left),
            _ => return None,
        };
        (self.modes.swap_arrows && self.cursor_right_to_left()).then_some(swapped)
    }

    fn cursor_right_to_left(&self) -> bool {
        let lines = self.lines();
        let mut line = self.screen_line() + self.cursor.row as u64;
        for _ in 0..MAX_PARAGRAPH_ROWS {
            match line.checked_sub(1).and_then(|above| lines.row(above)) {
                Some(row) if row.wrapped => line -= 1,
                _ => break,
            }
        }
        lines.row(line).is_some_and(|row| row.bidi.rtl)
    }

    fn view_pos(&self, row: u16, col: u16) -> Pos {
        let row = usize::from(row).min(self.shown_rows() - 1);
        Pos {
            line: self.screen_line() - self.view as u64 + row as u64,
            col: usize::from(col).min(self.cols - 1),
        }
    }

    fn view_top(&self) -> u64 {
        self.screen_line() - self.view as u64
    }

    fn view_end(&self) -> Pos {
        Pos {
            line: self.view_top() + self.shown_rows() as u64 - 1,
            col: usize::MAX,
        }
    }

    fn search_next(&mut self, older: bool) -> SearchState {
        let origin = match self.search.as_ref().map(|search| search.current()) {
            None => return SearchState::Idle,
            Some(Some(current)) => Some(current.start),
            Some(None) => None,
        };
        let (origin, inclusive) = match (origin, older) {
            (Some(origin), _) => (origin, false),
            (None, true) => (self.view_end(), true),
            (None, false) => (
                Pos {
                    line: self.view_top(),
                    col: 0,
                },
                true,
            ),
        };
        if let Some(search) = &mut self.search {
            search.start(older, origin, inclusive);
        }
        SearchState::Searching
    }

    fn continue_search(&mut self) -> SearchState {
        let Some(mut search) = self.search.take() else {
            return SearchState::Idle;
        };
        if search.state() == SearchState::Searching
            && let Some(found) = search.step(&self.lines())
        {
            self.reveal(found);
        }
        let state = search.state();
        self.search = Some(search);
        state
    }

    fn reveal(&mut self, found: Match) {
        if self.alternate_active {
            return;
        }
        let top = self.view_top();
        let bottom = top + self.rows as u64 - 1;
        if found.start.line >= top && found.end.line <= bottom {
            return;
        }
        let span = found.end.line - found.start.line + 1;
        let above = (self.rows as u64).saturating_sub(span) / 2;
        let wanted = found.start.line.saturating_sub(above);
        let view = self.screen_line().saturating_sub(wanted);
        self.set_view(usize::try_from(view).unwrap_or(usize::MAX));
    }

    fn find_link(&mut self, row: u16, col: u16) -> Option<(Link, Hovered)> {
        let mut pos = self.view_pos(row, col);
        let mut text = std::mem::take(&mut self.text);
        let found = {
            let lines = self.lines();
            let cell = lines.cell(pos).copied();
            if cell.is_some_and(|cell| cell.width() == CellWidth::WideTail) && pos.col > 0 {
                pos.col -= 1;
            }
            match lines.cell(pos).map(Cell::link).filter(|&link| link != 0) {
                Some(link) => self.links.uri(link).map(|uri| {
                    let link_found = Link {
                        uri: uri.to_owned(),
                        declared: true,
                    };
                    (link_found, Hovered::Declared(link))
                }),
                None => links::url_at(&lines, &mut text, pos).map(|(place, uri)| {
                    let link = Link {
                        uri,
                        declared: false,
                    };
                    (link, Hovered::Found(place))
                }),
            }
        };
        self.text = text;
        found
    }

    fn mark_hovered(&mut self) {
        self.hovered_lines.clear();
        self.hovered.clear();
        let Some((row, col)) = self.hover else {
            return;
        };
        let Some((_, hovered)) = self.find_link(row, col) else {
            return;
        };
        let top = self.view_top();
        let bottom = top + self.shown_rows() as u64 - 1;
        let cols = self.cols;
        let lines = self.lines();
        let mut marked = Vec::new();
        match hovered {
            Hovered::Declared(link) => {
                for line in top..=bottom {
                    let Some(row) = lines.row(line) else {
                        continue;
                    };
                    let cells = &row.cells;
                    let mut col = 0;
                    while col < cells.len() {
                        if cells[col].link() != link {
                            col += 1;
                            continue;
                        }
                        let from = col;
                        while col < cells.len() && cells[col].link() == link {
                            col += 1;
                        }
                        marked.push((line, to_u16(from)..to_u16(col)));
                    }
                }
            }
            Hovered::Found(place) => {
                for line in place.start.line.max(top)..=place.end.line.min(bottom) {
                    let from = if line == place.start.line {
                        place.start.col
                    } else {
                        0
                    };
                    let to = if line == place.end.line {
                        place.end.col + 1
                    } else {
                        cols
                    };
                    marked.push((line, to_u16(from)..to_u16(to.min(cols))));
                }
            }
        }
        for (line, cols) in marked {
            self.hovered_lines.push(line);
            self.hovered.push(cols);
        }
    }

    fn set_link(&mut self, params: &[u8], uri: &[u8]) {
        self.cursor.pen.link = match links::parse(params, uri) {
            None => 0,
            Some((id, uri)) => match self.links.find(id.as_deref(), &uri) {
                Some(link) => link,
                None => {
                    if self.links.wants_collect() {
                        self.collect_links();
                    }
                    self.links.add(id.as_deref(), &uri)
                }
            },
        };
    }

    fn collect_links(&mut self) {
        let rows = self.primary.rows.iter_mut().chain(&mut self.alternate.rows);
        let len = self.scrollback.len();
        let rows = rows.chain(self.scrollback.rows_mut(0, len));
        let saved = self
            .saved
            .iter_mut()
            .flatten()
            .map(|saved| &mut saved.pen.link);
        let mut pens: Vec<&mut u16> = std::iter::once(&mut self.cursor.pen.link)
            .chain(saved)
            .collect();
        self.links.collect(rows, &mut pens);
    }

    fn forget_search(&mut self) {
        if let Some(search) = &mut self.search {
            search.forget();
        }
    }

    fn mark_found(&mut self) {
        let Some(mut search) = self.search.take() else {
            return;
        };
        let top = self.view_top();
        let lines = self.lines();
        let seen = Seen {
            top,
            bottom: top + self.shown_rows() as u64 - 1,
            changes: self.active().changes(),
            first: lines.first,
            last: lines.last(),
        };
        search.mark(&lines, seen);
        self.search = Some(search);
    }

    fn set_selection(&mut self, kind: SelectionKind, anchor: Pos, head: Pos) {
        self.scrollback.take_fresh();
        let since = self.active().changes();
        self.selection = Some(self.lines().select(kind, anchor, head, since));
    }

    fn check_selection(&mut self) {
        let fresh = self.scrollback.take_fresh() as u64;
        let Some(selection) = &self.selection else {
            return;
        };
        let lines = self.lines();
        let (start, end) = (selection.start.line, selection.end.line);
        let first = (self.screen_line() - fresh).max(start);
        let changed =
            start < lines.first || (first..=end).any(|line| lines.changed(selection, line));
        let since = self.active().changes();
        if changed {
            self.selection = None;
        } else if let Some(selection) = &mut self.selection {
            selection.since = since;
        }
    }

    fn erased(&self) -> Style {
        self.cursor.pen.erased()
    }

    fn resize(&mut self, cols: usize, rows: usize) {
        if cols == self.cols && rows == self.rows {
            return;
        }
        self.leave_copy();
        self.selection = None;
        self.forget_search();
        self.resize_primary(cols, rows);
        if self.alternate_active {
            let removed = self
                .alternate
                .resize(cols, rows, self.cursor.row, &mut self.clusters);
            self.cursor.row = self.cursor.row.saturating_sub(removed);
            self.cursor = clamp(self.cursor, cols, rows);
            for place in [&mut self.prompt_at, &mut self.open_prompt] {
                if let Some(at) = *place
                    && at.alternate
                {
                    *place = at.line.checked_sub(removed as u64).map(|line| Place {
                        alternate: true,
                        line,
                    });
                }
            }
            let region = 0..self.rows.max(rows) as u64;
            self.graphics.scroll(1, region, true, true, removed);
        } else {
            self.alternate.resize(cols, rows, 0, &mut self.clusters);
        }
        let old = self.tabs.len();
        self.tabs.resize(cols, false);
        for (col, tab) in self.tabs.iter_mut().enumerate().skip(old) {
            *tab = col.is_multiple_of(TAB_WIDTH);
        }
        self.cols = cols;
        self.rows = rows;
        self.top = 0;
        self.bottom = rows - 1;
        self.last_cell = None;
    }

    fn resize_primary(&mut self, cols: usize, rows: usize) {
        const TOP: usize = 0;
        const VIEW: usize = 1;
        const CURSOR: usize = 2;
        const SAVED: usize = 3;
        const PROMPT: usize = 4;
        const OPEN: usize = 5;
        let keep = if cols == self.cols {
            rows.saturating_sub(self.rows)
        } else {
            usize::MAX
        };
        let mut all = self.scrollback.take_back(keep);
        let first = self.scrollback.evicted() + self.scrollback.len() as u64;
        let base = all.len();
        all.append(&mut self.primary.rows);
        let (cursor, saved) = if self.alternate_active {
            (self.saved[0], None)
        } else {
            (Some(self.cursor), self.saved[0])
        };
        let at = |cursor: Option<Cursor>| {
            cursor.map_or(Point { row: 0, col: 0 }, |c| Point {
                row: base + c.row,
                col: c.col,
            })
        };
        let tracked = |place: Option<Place>| {
            let place = place.filter(|place| !place.alternate)?;
            let row = usize::try_from(place.line.checked_sub(first)?).ok()?;
            (row < all.len()).then_some(row)
        };
        let places = [tracked(self.prompt_at), tracked(self.open_prompt)];
        let mut points = vec![
            Point { row: base, col: 0 },
            Point {
                row: base.saturating_sub(self.view),
                col: 0,
            },
            at(cursor),
            at(saved),
            Point {
                row: places[0].unwrap_or(0),
                col: 0,
            },
            Point {
                row: places[1].unwrap_or(0),
                col: 0,
            },
        ];
        self.graphics.anchors(0, first, &mut points);
        let mut lines = reflow(all, cols, &mut points);
        let mut start = points[TOP].row;
        let mut end = lines.len();
        let cursor_row = cursor.map(|_| points[CURSOR].row);
        if end - start > rows {
            let mut excess = end - start - rows;
            let floor = cursor_row.unwrap_or(start);
            while excess > 0 && end - 1 > floor && lines[end - 1].is_blank() {
                end -= 1;
                excess -= 1;
            }
            start += excess;
        } else if cursor_row.is_none_or(|row| row + 1 == end) {
            start -= (rows - (end - start)).min(start);
        }
        lines.truncate(end);
        let moved = |point: Point| {
            (point.row < end).then_some(Place {
                alternate: false,
                line: first + point.row as u64,
            })
        };
        if places[0].is_some() {
            self.prompt_at = moved(points[PROMPT]);
        }
        if places[1].is_some() {
            self.open_prompt = moved(points[OPEN]);
        }
        let screen = lines.split_off(start);
        for line in lines {
            let mut row = self.primary.make_row(line);
            self.scrollback.push(&mut row, &self.clusters);
        }
        self.primary.rebuild(cols, rows, screen);
        let end = first + (start + rows) as u64;
        self.graphics.reanchor(0, first, end, &points[OPEN + 1..]);
        self.set_view(if self.view == 0 {
            0
        } else if self.view > base {
            self.view + start - base
        } else {
            start.saturating_sub(points[VIEW].row)
        });
        let place = |cursor: Cursor, point: Point| {
            let Some(row) = point.row.checked_sub(start) else {
                return Cursor {
                    row: 0,
                    col: 0,
                    wrap_next: false,
                    ..cursor
                };
            };
            let mut cursor = Cursor {
                row,
                col: point.col,
                ..cursor
            };
            if cursor.wrap_next && cursor.col + 1 < cols {
                cursor.col += 1;
                cursor.wrap_next = false;
            }
            clamp(cursor, cols, rows)
        };
        if let Some(cursor) = cursor {
            let cursor = place(cursor, points[CURSOR]);
            if self.alternate_active {
                self.saved[0] = Some(cursor);
            } else {
                self.cursor = cursor;
            }
        }
        if let Some(saved) = saved {
            self.saved[0] = Some(place(saved, points[SAVED]));
        }
    }

    fn last_output(&self) -> Option<String> {
        let lines = self.lines();
        let mut end = self.cursor_pos();
        for line in (lines.first..=end.line).rev() {
            for (at, starts_output) in row_marks(&lines, line).into_iter().rev().flatten() {
                if !starts_output {
                    end = end.min(at);
                } else if let Some(text) = lines.output(at, end) {
                    return Some(text);
                }
            }
        }
        None
    }

    fn cursor_pos(&self) -> Pos {
        Pos {
            line: self.screen_line() + self.cursor.row as u64,
            col: self.cursor.col + usize::from(self.cursor.wrap_next),
        }
    }

    fn output_around(&self, at: Pos) -> Option<(Pos, Pos)> {
        let lines = self.lines();
        let cursor = self.cursor_pos();
        let before = (lines.first..=at.line)
            .rev()
            .flat_map(|line| row_marks(&lines, line).into_iter().rev().flatten())
            .find(|&(pos, _)| pos <= at)?;
        let mut after = (before.0.line..=cursor.line.max(at.line))
            .flat_map(|line| row_marks(&lines, line).into_iter().flatten())
            .skip_while(|&(pos, _)| pos < before.0)
            .skip(1);
        let start = match before {
            (start, true) => start,
            (_, false) => match after.next()? {
                (start, true) => start,
                (_, false) => return None,
            },
        };
        let end = after
            .find(|&(pos, starts_output)| !starts_output && pos >= start)
            .map_or(cursor, |(pos, _)| pos);
        let mut last = copy::backward(&lines, end)?;
        while last > start && copy::blank(&lines, last) {
            last = copy::backward(&lines, last)?;
        }
        (last >= start && !copy::blank(&lines, last)).then_some((start, lines.head(last)))
    }

    fn set_copy_at(&mut self, at: Pos) {
        let Some(copy) = &mut self.copy else {
            return;
        };
        copy.at = at;
        if let Some(selection) = &self.selection {
            let (kind, anchor) = (selection.kind, selection.anchor);
            self.set_selection(kind, anchor, at);
        }
        let (screen, top, rows) = (self.screen_line(), self.view_top(), self.rows as u64);
        if at.line < top {
            self.set_view(usize::try_from(screen - at.line).unwrap_or(usize::MAX));
        } else if at.line >= top + rows {
            let view = (screen + rows - 1).saturating_sub(at.line);
            self.set_view(usize::try_from(view).unwrap_or(0));
        }
    }

    fn leave_copy(&mut self) {
        if let Some(copy) = self.copy.take() {
            self.selection = None;
            if copy.bottom {
                self.set_view(0);
            }
        }
    }

    fn scroll_to_prompt(&mut self, forward: bool) {
        if self.alternate_active {
            return;
        }
        let screen = self.screen_line();
        let top = screen - self.view as u64;
        let found = {
            let lines = self.lines();
            let prompt = |line: &u64| {
                lines
                    .row(*line)
                    .is_some_and(|row| row.marks.prompt.is_some())
            };
            if forward {
                (top + 1..screen + self.rows as u64).find(prompt)
            } else {
                (lines.first..top).rev().find(prompt)
            }
        };
        if let Some(line) = found {
            self.set_view(usize::try_from(screen.saturating_sub(line)).unwrap_or(usize::MAX));
        }
    }

    fn set_view(&mut self, view: usize) {
        self.view = view.min(self.scrollback.len());
        self.fraction = 0;
    }

    fn clamp_view(&mut self) {
        if self.view > self.scrollback.len() {
            self.set_view(self.view);
        }
    }

    fn scroll_view_by(&mut self, rows: f64) {
        let moved = (rows * ROW_PARTS as f64).round() as i128;
        let oldest = self.scrollback.len() as i128 * ROW_PARTS;
        let position = self.view as i128 * ROW_PARTS - i128::from(self.fraction);
        let position = position.saturating_add(moved).clamp(0, oldest);
        let view = (position + ROW_PARTS - 1) / ROW_PARTS;
        self.view = view as usize;
        self.fraction = (view * ROW_PARTS - position) as u16;
    }

    fn fraction(&self) -> f32 {
        f32::from(self.fraction) / ROW_PARTS as f32
    }

    fn copy_cursor(&mut self) -> Option<SnapshotCursor> {
        let lines = self.lines();
        let (first, last) = (lines.first, lines.last());
        let copy = self.copy.as_mut()?;
        copy.at.line = copy.at.line.clamp(first, last);
        let line = copy.at.line;
        let top = self.view_top();
        let row = line
            .checked_sub(top)
            .filter(|&row| row < self.shown_rows() as u64);
        Some(SnapshotCursor {
            row: row.map_or(0, |row| u16::try_from(row).unwrap_or(u16::MAX)),
            col: to_u16(self.copy.as_ref()?.at.col),
            visible: row.is_some(),
            shape: CursorShape::Block,
            blink: CursorBlink::Off,
            line,
            shown: true,
        })
    }

    fn shown_rows(&self) -> usize {
        self.rows + usize::from(self.view > 0)
    }

    fn snapshot(&mut self, snap: &mut Snapshot) {
        self.mark_found();
        self.mark_hovered();
        let (cols, rows, view) = (self.cols, self.shown_rows(), self.view);
        let fraction = self.fraction();
        let row = self.cursor.row.saturating_add(view);
        let above = match self.alternate_active {
            true => 0,
            false => self.scrollback.evicted() + self.scrollback.len() as u64,
        };
        let cursor = match self.copy_cursor() {
            Some(cursor) => cursor,
            None => SnapshotCursor {
                row: to_u16(row.min(rows - 1)),
                col: to_u16(self.cursor.col),
                visible: self.modes.cursor_visible && row < rows,
                shape: self.shape,
                blink: self.blink,
                line: above + self.cursor.row as u64,
                shown: self.modes.cursor_visible,
            },
        };
        let reverse_video = self.modes.reverse_video;
        let (above, below, long) = self.context();
        let top = self.view_top();
        let shown = top..top + rows as u64;
        let selection = self.selection.as_ref();
        let search = self.search.as_ref();
        let (hovered_lines, hovered) = (&self.hovered_lines, &self.hovered);
        let columns = |(row, line)| {
            if !shown.contains(&line) {
                return (row, None);
            }
            let start = hovered_lines.partition_point(|&at| at < line);
            let end = hovered_lines.partition_point(|&at| at <= line);
            let marks = Marks {
                selected: selection.and_then(|s| columns(s, line, cols)),
                found: search.map_or(&[][..], |search| search.found(line)),
                hovered: &hovered[start..end],
            };
            (row, Some(marks))
        };
        let clusters = &self.clusters;
        if self.alternate_active {
            let rows = self.alternate.rows.iter_mut().zip(0..).map(columns);
            snap.update(rows, clusters, cols, cursor, reverse_video, fraction);
        } else {
            let len = self.scrollback.len();
            let first = self.scrollback.evicted();
            let start = len - view - above;
            let end = len - view + rows + below;
            let history = self.scrollback.rows_mut(start.min(len), end.min(len));
            let screen = self.primary.rows.iter_mut();
            let screen = screen
                .skip(start.saturating_sub(len))
                .take(end.saturating_sub(start.max(len)));
            let rows = history
                .chain(screen)
                .zip(first + start as u64..)
                .map(columns);
            snap.update(rows, clusters, cols, cursor, reverse_video, fraction);
        }
        let screen = usize::from(self.alternate_active);
        let first = match self.alternate_active {
            true => 0,
            false => self.scrollback.evicted(),
        };
        let lines = top..top + rows as u64;
        self.graphics
            .show(screen, first, lines, cols, snap.images_mut());
        snap.set_cursor_in_view(row < rows && self.copy.is_none());
        snap.set_copy_mode(self.copy.is_some());
        snap.set_long(long);
    }

    fn context(&self) -> (usize, usize, [bool; 2]) {
        if self.alternate_active {
            return (0, 0, [false; 2]);
        }
        let lines = self.lines();
        let wrapped = |line: u64| lines.row(line).is_some_and(|row| row.wrapped);
        let limit = MAX_PARAGRAPH_ROWS as u64;
        let top = self.view_top();
        let bottom = top + self.shown_rows() as u64 - 1;
        let above = (1..=limit)
            .take_while(|&n| n <= top && wrapped(top - n))
            .count() as u64;
        let below = (0..limit)
            .take_while(|&n| wrapped(bottom + n) && lines.row(bottom + n + 1).is_some())
            .count() as u64;
        let end = (top..bottom).find(|&line| !wrapped(line)).unwrap_or(bottom);
        let start = (top..bottom)
            .rev()
            .find(|&line| !wrapped(line))
            .map_or(top, |line| line + 1);
        let whole = end == bottom;
        let first = above + end - top + 1 + if whole { below } else { 0 };
        let last = below + bottom - start + 1 + if whole { above } else { 0 };
        let long = [first > limit, last > limit];
        let kept = |long: bool, rows: u64| if long { 0 } else { rows as usize };
        (kept(long[0], above), kept(long[1], below), long)
    }

    fn end_text(&mut self) {
        self.last_cell = None;
    }

    fn put_run(&mut self, mut text: &[u8]) {
        let charset = self.cursor.charsets[self.cursor.gl];
        if charset != Charset::Ascii || self.cursor.single.is_some() || self.modes.insert {
            for &byte in text {
                self.print_char(char::from(byte));
            }
        } else {
            while let Some((&first, rest)) = text.split_first()
                && self.last_cell.is_some()
                && !self.last_simple
            {
                self.print_char(char::from(first));
                text = rest;
            }
            if let [byte] = *text {
                self.put_one(byte);
                return;
            }
            while !text.is_empty() {
                text = self.put_ascii(text);
            }
        }
    }

    fn put_one(&mut self, byte: u8) {
        if self.cursor.wrap_next {
            self.wrap();
        }
        let (row, col) = (self.cursor.row, self.cursor.col);
        self.cover(row, col..col + 1);
        let pen = self.cursor.pen;
        let (grid, clusters) = self.grid_and_clusters();
        let cells = &mut grid.row_mut_until(row, col + 1).cells;
        split_wide(cells, col, col + 1, clusters);
        cells[col] = Cell::new(char::from(byte), pen, CellWidth::Narrow);
        self.last_cell = Some((row, col));
        self.last_simple = true;
        self.last_char = Some((char::from(byte), 1));
        self.advance_cursor(1);
    }

    fn put_ascii<'a>(&mut self, text: &'a [u8]) -> &'a [u8] {
        if self.cursor.wrap_next {
            self.wrap();
        }
        let (row, col) = (self.cursor.row, self.cursor.col);
        let (now, rest) = text.split_at(text.len().min(self.cols - col));
        self.cover(row, col..col + now.len());
        let pen = self.cursor.pen;
        let (grid, clusters) = self.grid_and_clusters();
        let cells = &mut grid.row_mut_until(row, col + now.len()).cells;
        split_wide(cells, col, col + now.len(), clusters);
        for (cell, &byte) in cells[col..].iter_mut().zip(now) {
            *cell = Cell::new(char::from(byte), pen, CellWidth::Narrow);
        }
        if let Some(&last) = now.last() {
            self.last_cell = Some((row, col + now.len() - 1));
            self.last_simple = true;
            self.last_char = Some((char::from(last), 1));
        }
        self.advance_cursor(now.len());
        rest
    }

    fn print_char(&mut self, c: char) {
        let set = self.cursor.single.take().unwrap_or(self.cursor.gl);
        let c = self.cursor.charsets[set].map(c);
        if bidi::directional(c) {
            return;
        }
        let (width, simple) = self.chars.width_and_simple(c, &mut self.scratch);
        let Some(width) = width else {
            return;
        };
        if let Some((row, col)) = self.last_cell
            && !(self.last_simple && simple && width > 0)
            && self.join(row, col, c, width)
        {
            return;
        }
        if width > 0 {
            self.put_char(c, width, simple);
        }
    }

    fn join(&mut self, row: usize, col: usize, c: char, width: usize) -> bool {
        let grapheme = self.modes.grapheme;
        let cell = &self.active().rows[row].cells[col];
        let (base, narrow) = (cell.base(), cell.width() == CellWidth::Narrow);
        let rest = self.clusters.rest(cell);
        let joins = if grapheme {
            let class = self.chars.class(c, &mut self.scratch);
            cluster::joins(base, rest, c, class, &mut self.scratch, &mut self.chars)
        } else {
            width == 0
        };
        let push = joins && 1 + rest.chars().count() < MAX_CLUSTER_CHARS;
        let widens =
            push && grapheme && narrow && cluster::widens(base, rest, c, width, &mut self.scratch);
        if push {
            self.last_simple = false;
            let mut cell = self.active().rows[row].cells[col];
            self.clusters.join(&mut cell, c);
            self.grid().row_mut_until(row, col + 1).cells[col] = cell;
            if self.clusters.full() {
                self.collect_clusters();
            }
        }
        if widens {
            self.widen(row, col);
        }
        joins
    }

    fn collect_clusters(&mut self) {
        let rows = self.primary.rows.iter_mut().chain(&mut self.alternate.rows);
        let len = self.scrollback.len();
        let rows = rows.chain(self.scrollback.rows_mut(0, len));
        self.clusters.collect(rows);
    }

    fn widen(&mut self, row: usize, col: usize) {
        if col + 1 < self.cols {
            let end = if self.modes.insert {
                self.cols
            } else {
                col + 2
            };
            self.cover(row, col + 1..end);
            if self.modes.insert {
                let erased = self.erased();
                let (grid, clusters) = self.grid_and_clusters();
                grid.insert_cells(row, col + 1, 1, erased, clusters);
            }
            let (grid, clusters) = self.grid_and_clusters();
            let cells = &mut grid.row_mut_until(row, col + 2).cells;
            split_wide(cells, col + 1, col + 2, clusters);
            cells[col].set_width(CellWidth::Wide);
            cells[col + 1] = Cell::new(' ', *cells[col].style(), CellWidth::WideTail);
            self.cursor.col = col + 1;
            self.advance_cursor(1);
        } else if self.modes.autowrap {
            let pad = Cell::new(' ', self.erased(), CellWidth::WrapPad);
            let mut cell = std::mem::replace(&mut self.grid().row_mut(row).cells[col], pad);
            self.wrap();
            cell.set_width(CellWidth::Wide);
            let style = *cell.style();
            let (row, col) = (self.cursor.row, self.cursor.col);
            self.cover(row, col..col + 2);
            let (grid, clusters) = self.grid_and_clusters();
            let cells = &mut grid.row_mut(row).cells;
            split_wide(cells, col, col + 2, clusters);
            cells[col] = cell;
            cells[col + 1] = Cell::new(' ', style, CellWidth::WideTail);
            self.last_cell = Some((row, col));
            self.advance_cursor(2);
        }
    }

    fn put_char(&mut self, c: char, width: usize, simple: bool) {
        if self.cursor.wrap_next {
            self.wrap();
        }
        if width == 2 && self.cursor.col + 1 == self.cols {
            if !self.modes.autowrap {
                return;
            }
            let pad = Cell::new(' ', self.erased(), CellWidth::WrapPad);
            let (row, col) = (self.cursor.row, self.cursor.col);
            self.cover(row, col..col + 1);
            let (grid, clusters) = self.grid_and_clusters();
            let cells = &mut grid.row_mut(row).cells;
            split_wide(cells, col, col + 1, clusters);
            cells[col] = pad;
            self.wrap();
        }
        self.put_chars(c, width, simple, 1);
    }

    fn put_chars(&mut self, c: char, width: usize, simple: bool, count: usize) {
        let (row, col) = (self.cursor.row, self.cursor.col);
        let span = count * width;
        let end = if self.modes.insert {
            self.cols
        } else {
            col + span
        };
        self.cover(row, col..end);
        let pen = self.cursor.pen;
        if self.modes.insert {
            let erased = self.erased();
            let (grid, clusters) = self.grid_and_clusters();
            grid.insert_cells(row, col, span, erased, clusters);
        }
        let (grid, clusters) = self.grid_and_clusters();
        let cells = &mut grid.row_mut_until(row, col + span).cells;
        split_wide(cells, col, col + span, clusters);
        let run = &mut cells[col..col + span];
        if width == 2 {
            for [head, tail] in run.as_chunks_mut::<2>().0 {
                *head = Cell::new(c, pen, CellWidth::Wide);
                *tail = Cell::new(' ', pen, CellWidth::WideTail);
            }
        } else {
            run.fill(Cell::new(c, pen, CellWidth::Narrow));
        }
        self.last_cell = Some((row, col + span - width));
        self.last_simple = simple;
        self.last_char = Some((c, width));
        self.advance_cursor(span);
    }

    fn advance_cursor(&mut self, width: usize) {
        let col = self.cursor.col + width;
        if col >= self.cols {
            self.cursor.col = self.cols - 1;
            self.cursor.wrap_next = self.modes.autowrap;
        } else {
            self.cursor.col = col;
        }
    }

    fn cover(&mut self, row: usize, cols: Range<usize>) {
        self.cover_rows(row..row + 1, cols);
    }

    fn cover_rows(&mut self, rows: Range<usize>, cols: Range<usize>) {
        let screen = usize::from(self.alternate_active);
        if rows.is_empty() || cols.is_empty() || !self.graphics.has_bound(screen) {
            return;
        }
        let line = self.screen_line();
        let lines = line + rows.start as u64..line + rows.end as u64;
        self.graphics.cover(screen, lines, cols);
    }

    fn wrap(&mut self) {
        let row = self.cursor.row;
        self.grid().set_wrapped(row, true);
        self.index();
        self.cursor.col = 0;
    }

    fn repeat(&mut self, n: usize) {
        let Some((c, width)) = self.last_char else {
            return;
        };
        let simple = self.chars.class(c, &mut self.scratch) == Class::Simple;
        let mut left = n.min(self.cols * self.rows);
        while left > 0 {
            if self.cursor.wrap_next {
                self.wrap();
            }
            let fit = (self.cols - self.cursor.col) / width;
            if fit == 0 {
                if !self.modes.autowrap {
                    return;
                }
                self.put_char(c, width, simple);
                left -= 1;
                continue;
            }
            let run = left.min(fit);
            self.put_chars(c, width, simple, run);
            if !self.modes.autowrap {
                return;
            }
            left -= run;
        }
    }

    fn index(&mut self) {
        self.cursor.wrap_next = false;
        if self.cursor.row == self.bottom {
            self.scroll_up(1);
        } else if self.cursor.row + 1 < self.rows {
            self.cursor.row += 1;
        }
    }

    fn reverse_index(&mut self) {
        self.cursor.wrap_next = false;
        if self.cursor.row == self.top {
            self.scroll_down(1);
        } else if self.cursor.row > 0 {
            self.cursor.row -= 1;
        }
    }

    fn scroll_up(&mut self, n: usize) {
        let (top, bottom, erased) = (self.top, self.bottom, self.erased());
        if self.alternate_active || top > 0 {
            self.grid().scroll_up(top, bottom, n, erased, None);
            self.scroll_images(top, bottom, n, true);
            return;
        }
        let line = self.screen_line();
        let history = Some((&mut self.scrollback, &self.clusters));
        self.primary.scroll_up(top, bottom, n, erased, history);
        if bottom + 1 < self.rows && self.graphics.has_placements(0) {
            let end = line + bottom as u64 + 1;
            let count = n.min(bottom + 1) as u64;
            self.graphics.hold_below(0, line, end, count);
        }
        if self.view > 0 || self.copy.is_some() {
            self.view = self.view.saturating_add(n.min(bottom + 1));
            self.clamp_view();
        }
    }

    fn scroll_down(&mut self, n: usize) {
        let (top, bottom, erased) = (self.top, self.bottom, self.erased());
        self.grid().scroll_down(top, bottom, n, erased);
        self.scroll_images(top, bottom, n, false);
    }

    fn scroll_images(&mut self, top: usize, bottom: usize, n: usize, up: bool) {
        let screen = usize::from(self.alternate_active);
        if !self.graphics.has_placements(screen) {
            return;
        }
        let line = self.screen_line();
        let region = line + top as u64..line + bottom as u64 + 1;
        let open = bottom + 1 == self.rows;
        self.graphics.scroll(screen, region, open, up, n);
    }

    fn images_at(&self) -> At {
        At {
            screen: usize::from(self.alternate_active),
            first: match self.alternate_active {
                true => 0,
                false => self.scrollback.evicted(),
            },
            line: self.screen_line(),
            rows: self.rows,
            cols: self.cols,
            row: self.cursor.row,
            col: self.cursor.col,
            cell: self.cell,
        }
    }

    fn move_past_image(&mut self, cols: usize, rows: usize) {
        let target = self.cursor.col.saturating_add(cols);
        let wraps = target >= self.cols;
        self.index_through_image(rows.saturating_sub(1) + usize::from(wraps));
        self.cursor.wrap_next = false;
        self.cursor.col = if wraps { 0 } else { target };
    }

    fn index_through_image(&mut self, rows: usize) {
        let before = match (self.top..=self.bottom).contains(&self.cursor.row) {
            true => self.bottom - self.cursor.row,
            false => 0,
        };
        for _ in 0..rows.min(before + self.rows) {
            self.index();
        }
    }

    fn end_iterm(&mut self, cancelled: bool) {
        let at = self.images_at();
        if let Some(inline) = self.graphics.iterm_end(cancelled, &at) {
            self.put_inline(inline);
        }
    }

    fn put_inline(&mut self, inline: Inline) {
        let (row, col, erased) = (self.cursor.row, self.cursor.col, self.erased());
        let end = col.saturating_add(inline.cols);
        let rows = row..row.saturating_add(inline.rows).min(self.rows);
        let (grid, clusters) = self.grid_and_clusters();
        for row in rows {
            grid.erase(row, col, end, erased, clusters);
        }
        if inline.stay {
            return;
        }
        self.index_through_image(inline.rows.saturating_sub(1));
        if end < self.cols {
            self.cursor.col = end;
            self.cursor.wrap_next = false;
        } else {
            self.cursor.col = self.cols - 1;
            self.cursor.wrap_next = self.modes.autowrap;
        }
    }

    fn carriage_return(&mut self) {
        self.cursor.col = 0;
        self.cursor.wrap_next = false;
    }

    fn cursor_up(&mut self, n: usize) {
        let limit = if self.cursor.row >= self.top {
            self.top
        } else {
            0
        };
        self.cursor.row = self.cursor.row.saturating_sub(n).max(limit);
        self.cursor.wrap_next = false;
    }

    fn cursor_down(&mut self, n: usize) {
        let limit = if self.cursor.row <= self.bottom {
            self.bottom
        } else {
            self.rows - 1
        };
        self.cursor.row = self.cursor.row.saturating_add(n).min(limit);
        self.cursor.wrap_next = false;
    }

    fn set_col(&mut self, col: usize) {
        self.cursor.col = col.min(self.cols - 1);
        self.cursor.wrap_next = false;
    }

    fn set_row(&mut self, row: usize) {
        let (top, bottom) = self.origin_bounds();
        self.cursor.row = top.saturating_add(row).min(bottom);
        self.cursor.wrap_next = false;
    }

    fn goto(&mut self, row: usize, col: usize) {
        self.set_row(row);
        self.set_col(col);
    }

    fn origin_bounds(&self) -> (usize, usize) {
        if self.cursor.origin {
            (self.top, self.bottom)
        } else {
            (0, self.rows - 1)
        }
    }

    fn tab_forward(&mut self, n: usize) {
        for _ in 0..n {
            let col = self.cursor.col;
            if col + 1 >= self.cols {
                break;
            }
            self.cursor.col = (col + 1..self.cols)
                .find(|&c| self.tabs[c])
                .unwrap_or(self.cols - 1);
        }
    }

    fn tab_backward(&mut self, n: usize) {
        self.cursor.wrap_next = false;
        for _ in 0..n {
            let col = self.cursor.col;
            if col == 0 {
                break;
            }
            self.cursor.col = (0..col).rev().find(|&c| self.tabs[c]).unwrap_or(0);
        }
    }

    fn erase_display(&mut self, mode: u16) {
        let (row, col, rows, cols, erased) = (
            self.cursor.row,
            self.cursor.col,
            self.rows,
            self.cols,
            self.erased(),
        );
        self.cursor.wrap_next = false;
        match mode {
            0 => {
                self.cover(row, col..cols);
                self.cover_rows(row + 1..rows, 0..cols);
            }
            1 => {
                self.cover_rows(0..row, 0..cols);
                self.cover(row, 0..col + 1);
            }
            _ => {}
        }
        let (grid, clusters) = self.grid_and_clusters();
        match mode {
            0 => {
                grid.erase(row, col, cols, erased, clusters);
                grid.set_wrapped(row, false);
                grid.erase_rows(row + 1, rows, erased, clusters);
            }
            1 => {
                grid.erase_rows(0, row, erased, clusters);
                grid.erase(row, 0, col + 1, erased, clusters);
            }
            2 => {
                grid.erase_rows(0, rows, erased, clusters);
                let (screen, line) = (usize::from(self.alternate_active), self.screen_line());
                self.graphics.clear_screen(screen, line..line + rows as u64);
            }
            3 if !self.alternate_active => {
                self.scrollback.clear();
                self.collect_clusters();
                self.set_view(0);
                self.graphics.clear_history(0, self.screen_line());
            }
            _ => {}
        }
        if matches!(mode, 1 | 2) && !self.alternate_active {
            let len = self.scrollback.len();
            if let Some(last) = self.scrollback.rows_mut(len.saturating_sub(1), len).next() {
                last.wrapped = false;
            }
        }
    }

    fn erase_line(&mut self, mode: u16) {
        let (row, col, cols, erased) = (self.cursor.row, self.cursor.col, self.cols, self.erased());
        self.cursor.wrap_next = false;
        match mode {
            0 => self.cover(row, col..cols),
            1 => self.cover(row, 0..col + 1),
            2 => self.cover(row, 0..cols),
            _ => {}
        }
        let (grid, clusters) = self.grid_and_clusters();
        match mode {
            0 => {
                grid.erase(row, col, cols, erased, clusters);
                grid.set_wrapped(row, false);
            }
            1 => grid.erase(row, 0, col + 1, erased, clusters),
            2 => {
                grid.erase(row, 0, cols, erased, clusters);
                grid.set_wrapped(row, false);
                grid.rows[row].bidi = grid.bidi;
            }
            _ => {}
        }
    }

    fn erase_chars(&mut self, n: usize) {
        let (row, col, erased) = (self.cursor.row, self.cursor.col, self.erased());
        self.cursor.wrap_next = false;
        self.cover(row, col..col.saturating_add(n).min(self.cols));
        let (grid, clusters) = self.grid_and_clusters();
        grid.erase(row, col, col.saturating_add(n), erased, clusters);
    }

    fn insert_cells(&mut self, n: usize) {
        let (row, col, erased) = (self.cursor.row, self.cursor.col, self.erased());
        self.cursor.wrap_next = false;
        self.cover(row, col..self.cols);
        let (grid, clusters) = self.grid_and_clusters();
        grid.insert_cells(row, col, n, erased, clusters);
    }

    fn delete_cells(&mut self, n: usize) {
        let (row, col, erased) = (self.cursor.row, self.cursor.col, self.erased());
        self.cursor.wrap_next = false;
        self.cover(row, col..self.cols);
        let (grid, clusters) = self.grid_and_clusters();
        grid.delete_cells(row, col, n, erased, clusters);
    }

    fn insert_lines(&mut self, n: usize) {
        let (row, bottom, erased) = (self.cursor.row, self.bottom, self.erased());
        if row < self.top || row > bottom {
            return;
        }
        self.grid().scroll_down(row, bottom, n, erased);
        self.scroll_images(row, bottom, n, false);
        self.carriage_return();
    }

    fn delete_lines(&mut self, n: usize) {
        let (row, bottom, erased) = (self.cursor.row, self.bottom, self.erased());
        if row < self.top || row > bottom {
            return;
        }
        self.grid().scroll_up(row, bottom, n, erased, None);
        self.scroll_images(row, bottom, n, true);
        self.carriage_return();
    }

    fn set_margins(&mut self, top: u16, bottom: u16) {
        let top = usize::from(top.max(1)) - 1;
        let bottom = match bottom {
            0 => self.rows - 1,
            b => usize::from(b).min(self.rows) - 1,
        };
        if top >= bottom {
            return;
        }
        self.top = top;
        self.bottom = bottom;
        self.goto(0, 0);
    }

    fn save_cursor(&mut self) {
        self.saved[usize::from(self.alternate_active)] = Some(self.cursor);
    }

    fn restore_cursor(&mut self) {
        let saved = self.saved[usize::from(self.alternate_active)].unwrap_or_default();
        self.cursor = Cursor {
            row: saved.row.min(self.rows - 1),
            col: saved.col.min(self.cols - 1),
            wrap_next: saved.wrap_next && self.modes.autowrap,
            ..saved
        };
    }

    fn enter_alternate(&mut self, save: bool, clear: bool) {
        if self.alternate_active {
            return;
        }
        if save {
            self.save_cursor();
        }
        self.leave_copy();
        self.alternate_active = true;
        self.set_view(0);
        self.selection = None;
        self.forget_search();
        if clear {
            let (rows, erased) = (self.rows, self.erased());
            self.alternate
                .erase_rows(0, rows, erased, &mut self.clusters);
            self.graphics.clear(1);
        }
    }

    fn leave_alternate(&mut self, clear: bool, restore: bool) {
        if !self.alternate_active {
            return;
        }
        if clear {
            let (rows, erased) = (self.rows, self.erased());
            self.alternate
                .erase_rows(0, rows, erased, &mut self.clusters);
            self.graphics.clear(1);
        }
        self.leave_copy();
        self.alternate_active = false;
        self.selection = None;
        self.forget_search();
        for row in &mut self.alternate.rows {
            if !row.marks.is_empty() {
                row.marks = RowMarks::default();
                row.damaged = true;
            }
        }
        for place in [&mut self.prompt_at, &mut self.open_prompt] {
            if place.is_some_and(|place| place.alternate) {
                *place = None;
            }
        }
        if restore {
            self.restore_cursor();
        }
    }

    fn set_ansi_modes(&mut self, params: &Params, on: bool) {
        for param in params.iter() {
            match param.first() {
                Some(4) => self.modes.insert = on,
                Some(8) => {
                    self.set_bidi(Bidi {
                        implicit: on,
                        ..self.bidi
                    });
                    self.apply_bidi(false, true);
                }
                Some(20) => self.modes.newline = on,
                _ => {}
            }
        }
    }

    fn set_dec_modes(&mut self, params: &Params, on: bool) {
        for mode in params.iter().filter_map(|param| param.first().copied()) {
            self.set_dec_mode(mode, on);
        }
    }

    fn set_dec_mode(&mut self, mode: u16, on: bool) {
        match mode {
            1 => self.keys.cursor = on,
            3 if self.modes.column_switch => self.switch_columns(),
            5 => self.modes.reverse_video = on,
            6 => {
                self.cursor.origin = on;
                self.goto(0, 0);
            }
            7 => {
                self.modes.autowrap = on;
                self.cursor.wrap_next &= on;
            }
            25 => self.modes.cursor_visible = on,
            40 => self.modes.column_switch = on,
            66 => self.keys.keypad = on,
            47 if on => self.enter_alternate(false, false),
            47 => self.leave_alternate(false, false),
            1047 if on => self.enter_alternate(false, false),
            1047 => self.leave_alternate(true, false),
            1048 if on => self.save_cursor(),
            1048 => self.restore_cursor(),
            1049 if on => self.enter_alternate(true, true),
            1049 => self.leave_alternate(false, true),
            1000 => self.mouse.set_tracking(Tracking::Click, on),
            1002 => self.mouse.set_tracking(Tracking::Drag, on),
            1003 => self.mouse.set_tracking(Tracking::Motion, on),
            1004 => {
                self.modes.focus_events = on;
                if on {
                    self.report_focus();
                }
            }
            1006 => self.mouse.sgr = on,
            1007 => self.modes.alternate_scroll = on,
            1035 => self.keys.numeric_keypad = on,
            1243 => self.modes.swap_arrows = on,
            2004 => self.modes.bracketed_paste = on,
            2026 => self.modes.synchronized = on,
            2027 => self.modes.grapheme = on,
            2031 => self.modes.report_scheme = on,
            _ => {}
        }
    }

    fn save_dec_modes(&mut self, params: &Params) {
        for mode in params.iter().filter_map(|param| param.first().copied()) {
            match mode {
                3 => {}
                1000 | 1002 | 1003 => self.saved_modes.tracking = self.mouse.tracking,
                _ => {
                    if let Some(on) = self.dec_mode(mode) {
                        self.saved_modes.dec.insert(mode, on);
                    }
                }
            }
        }
    }

    fn restore_dec_modes(&mut self, params: &Params) {
        for mode in params.iter().filter_map(|param| param.first().copied()) {
            match mode {
                3 => {}
                1000 | 1002 | 1003 => {
                    let tracking = self.saved_modes.tracking;
                    self.mouse.set_tracking(tracking, true);
                }
                _ if self.dec_mode(mode).is_some() => {
                    let saved = self.saved_modes.dec.get(&mode).copied();
                    self.set_dec_mode(mode, saved.unwrap_or_else(|| dec_default(mode)));
                }
                _ => {}
            }
        }
    }

    fn set_key_modifiers(&mut self, params: &Params) {
        match params.get(0) {
            _ if params.len() > 2 => {}
            0..=2 => self.keys.other_keys = false,
            4 => self.keys.other_keys = params.len() == 2 && params.get(1) == 2,
            _ => {}
        }
    }

    fn set_cursor_style(&mut self, style: u16) {
        (self.shape, self.blink) = match style {
            0 => (CursorShape::Block, CursorBlink::Default),
            1 => (CursorShape::Block, CursorBlink::On),
            2 => (CursorShape::Block, CursorBlink::Off),
            3 => (CursorShape::Underline, CursorBlink::On),
            4 => (CursorShape::Underline, CursorBlink::Off),
            5 => (CursorShape::Bar, CursorBlink::On),
            6 => (CursorShape::Bar, CursorBlink::Off),
            _ => return,
        };
    }

    fn clear_tabs(&mut self, mode: u16) {
        match mode {
            0 => self.tabs[self.cursor.col] = false,
            3 => self.tabs.fill(false),
            _ => {}
        }
    }

    fn switch_columns(&mut self) {
        self.top = 0;
        self.bottom = self.rows - 1;
        self.erase_display(2);
        self.goto(0, 0);
    }

    fn alignment_test(&mut self) {
        self.top = 0;
        self.bottom = self.rows - 1;
        self.cursor.origin = false;
        self.cursor.pen = Style {
            fg: self.cursor.pen.fg,
            bg: self.cursor.pen.bg,
            ..Style::default()
        };
        let fill = Cell::new('E', self.cursor.pen, CellWidth::Narrow);
        self.cover_rows(0..self.rows, 0..self.cols);
        for row in 0..self.rows {
            let grid = self.grid();
            grid.row_mut(row).cells.fill(fill);
            grid.set_wrapped(row, false);
        }
        self.goto(0, 0);
    }

    fn soft_reset(&mut self) {
        self.modes.cursor_visible = true;
        self.keys.cursor = false;
        self.keys.keypad = false;
        self.keys.other_keys = false;
        self.modes.insert = false;
        self.modes.autowrap = true;
        self.cursor.origin = false;
        self.cursor.pen = Style::default();
        self.cursor.charsets = [Charset::Ascii; 4];
        self.cursor.gl = 0;
        self.cursor.single = None;
        self.top = 0;
        self.bottom = self.rows - 1;
        self.saved[usize::from(self.alternate_active)] = None;
        self.shape = CursorShape::default();
        self.blink = CursorBlink::default();
        self.modes.swap_arrows = true;
        self.set_bidi(Bidi::default());
    }

    fn reset(&mut self) {
        self.leave_copy();
        self.set_bidi(Bidi::default());
        self.primary.reset();
        self.alternate.reset();
        self.alternate_active = false;
        self.scrollback.clear();
        self.clusters = Clusters::new();
        self.links = Links::new();
        self.set_view(0);
        self.selection = None;
        self.forget_search();
        self.cursor = Cursor::default();
        self.saved = [None; 2];
        self.top = 0;
        self.bottom = self.rows - 1;
        self.tabs = default_tabs(self.cols);
        self.modes = Modes::default();
        self.saved_modes = SavedModes::default();
        self.keys = KeyModes::default();
        self.kitty = [FlagStack::default(); 2];
        self.pointers = [PointerStack::default(); 2];
        self.mouse = Mouse::default();
        self.shape = CursorShape::default();
        self.blink = CursorBlink::default();
        self.last_char = None;
        self.statuses.clear();
        self.status_changed();
        self.graphics.reset();
    }

    fn set_bidi(&mut self, bidi: Bidi) {
        self.bidi = bidi;
        self.primary.bidi = bidi;
        self.alternate.bidi = bidi;
    }

    fn select_direction(&mut self, path: u16) {
        let rtl = match path {
            0 | 1 => false,
            2 => true,
            _ => return,
        };
        self.set_bidi(Bidi { rtl, ..self.bidi });
        self.apply_bidi(true, false);
    }

    fn apply_bidi(&mut self, direction: bool, reordering: bool) {
        let row = self.cursor.row;
        let continued = match row.checked_sub(1) {
            Some(above) => self.active().rows[above].wrapped,
            None => {
                let len = self.scrollback.len();
                let last = len.checked_sub(1).and_then(|i| self.scrollback.get(i));
                !self.alternate_active && last.is_some_and(|row| row.wrapped)
            }
        };
        if self.cursor.col != 0 || continued {
            return;
        }
        let current = self.bidi;
        let rows = &mut self.grid().rows;
        for row in &mut rows[row..] {
            if direction {
                row.bidi.rtl = current.rtl;
            }
            if reordering {
                row.bidi.implicit = current.implicit;
            }
            if !row.wrapped {
                break;
            }
        }
    }

    fn sgr(&mut self, params: &Params) {
        match params.singles() {
            Some(values) => self.set_pen(values.chunks(1)),
            None => self.set_pen(params.iter()),
        }
    }

    fn set_pen<'a>(&mut self, mut iter: impl Iterator<Item = &'a [u16]>) {
        let pen = &mut self.cursor.pen;
        while let Some(param) = iter.next() {
            let Some(&code) = param.first() else {
                continue;
            };
            match code {
                0 => {
                    *pen = Style {
                        link: pen.link,
                        ..Style::default()
                    }
                }
                1 => pen.attrs.insert(Attrs::BOLD),
                2 => pen.attrs.insert(Attrs::FAINT),
                3 => pen.attrs.insert(Attrs::ITALIC),
                4 => {
                    if let Some(underline) = underline(param.get(1).copied()) {
                        pen.underline = underline;
                    }
                }
                5 | 6 => pen.attrs.insert(Attrs::BLINK),
                7 => pen.attrs.insert(Attrs::INVERSE),
                8 => pen.attrs.insert(Attrs::HIDDEN),
                9 => pen.attrs.insert(Attrs::STRIKE),
                21 => pen.underline = Underline::Double,
                22 => {
                    pen.attrs.remove(Attrs::BOLD);
                    pen.attrs.remove(Attrs::FAINT);
                }
                23 => pen.attrs.remove(Attrs::ITALIC),
                24 => pen.underline = Underline::None,
                25 => pen.attrs.remove(Attrs::BLINK),
                27 => pen.attrs.remove(Attrs::INVERSE),
                28 => pen.attrs.remove(Attrs::HIDDEN),
                29 => pen.attrs.remove(Attrs::STRIKE),
                30..=37 => pen.fg = indexed(code - 30),
                38 => {
                    if let Some(color) = extended_color(param, &mut iter) {
                        pen.fg = color;
                    }
                }
                39 => pen.fg = Color::Default,
                40..=47 => pen.bg = indexed(code - 40),
                48 => {
                    if let Some(color) = extended_color(param, &mut iter) {
                        pen.bg = color;
                    }
                }
                49 => pen.bg = Color::Default,
                53 => pen.attrs.insert(Attrs::OVERLINE),
                55 => pen.attrs.remove(Attrs::OVERLINE),
                58 => {
                    if let Some(color) = extended_color(param, &mut iter) {
                        pen.underline_color = color;
                    }
                }
                59 => pen.underline_color = Color::Default,
                90..=97 => pen.fg = indexed(code - 90 + 8),
                100..=107 => pen.bg = indexed(code - 100 + 8),
                _ => {}
            }
        }
    }
}

impl Actions for State {
    fn print(&mut self, c: char) {
        self.print_char(c);
    }

    fn print_ascii(&mut self, text: &[u8]) {
        self.put_run(text);
    }

    fn execute(&mut self, byte: u8) {
        self.end_text();
        match byte {
            0x08 => {
                self.cursor.col = self.cursor.col.saturating_sub(1);
                self.cursor.wrap_next = false;
            }
            0x09 => self.tab_forward(1),
            0x0a..=0x0c => {
                self.index();
                if self.modes.newline {
                    self.carriage_return();
                }
                self.apply_bidi(true, true);
            }
            0x07 => self.push_event(Event::Bell),
            0x0d => self.carriage_return(),
            0x0e => self.cursor.gl = 1,
            0x0f => self.cursor.gl = 0,
            _ => {}
        }
    }

    fn hook(&mut self, params: &Params, intermediates: &[u8], ignore: bool, byte: u8) {
        self.end_text();
        let query = !ignore
            && intermediates == b"+"
            && byte == b'q'
            && params.len() == 1
            && !params.given(0);
        self.capability_query = query.then(Vec::new);
    }

    fn put(&mut self, bytes: &[u8]) {
        self.end_text();
        let Some(query) = &mut self.capability_query else {
            return;
        };
        if query.len() + bytes.len() > terminfo::MAX_QUERY {
            self.capability_query = None;
        } else {
            query.extend_from_slice(bytes);
        }
    }

    fn unhook(&mut self, cancelled: bool) {
        self.end_text();
        if let Some(query) = self.capability_query.take()
            && !cancelled
        {
            terminfo::answer(&query, &mut self.replies);
        }
    }

    fn string_start(&mut self, kind: StringKind) {
        self.end_text();
        self.graphics.start(kind == StringKind::Apc);
    }

    fn string_put(&mut self, bytes: &[u8]) {
        self.end_text();
        self.graphics.put(bytes);
    }

    fn string_end(&mut self, cancelled: bool) {
        self.end_text();
        let at = self.images_at();
        if let Some((cols, rows)) = self.graphics.end(cancelled, &at, &mut self.replies) {
            self.move_past_image(cols, rows);
        }
    }

    fn osc_start(&mut self, string: &[u8]) {
        self.end_text();
        if let (b"1337", Some(rest)) = split_part(string) {
            self.graphics.iterm_start(rest);
        }
    }

    fn osc_put(&mut self, bytes: &[u8]) {
        self.graphics.iterm_put(bytes);
    }

    fn osc_end(&mut self, cancelled: bool) {
        self.end_iterm(cancelled);
    }

    fn osc_dispatch(&mut self, string: &[u8], bell_terminated: bool) {
        self.end_text();
        let (command, Some(rest)) = split_part(string) else {
            return;
        };
        match (command, split_part(rest)) {
            (b"0" | b"2", _) => self.set_title(rest),
            (b"4", _) => self.report_palette(rest, bell_terminated),
            (b"22", _) => self.pointer_shapes(rest, bell_terminated),
            (b"10", (b"?", None)) => self.report_color(10, bell_terminated),
            (b"11", (b"?", None)) => self.report_color(11, bell_terminated),
            (b"52", (targets, Some(data))) if !data.contains(&b';') => self.copy(targets, data),
            (b"133", (b"A", _)) => self.prompt_start(),
            (b"133", (b"C", _)) => self.output_start(),
            (b"133", (b"D", args)) => self.end_command(command::end(args)),
            (b"8", (params, Some(uri))) => self.set_link(params, uri),
            (b"9", (b"4", Some(progress))) => {
                let (state, value) = split_part(progress);
                let value = value.map(|value| split_part(value).0);
                if let Some(progress) = osc::progress(state, value) {
                    self.push_event(Event::Progress(progress));
                }
            }
            (b"9", (first, after)) if after.is_none() || !first.iter().all(u8::is_ascii_digit) => {
                self.notify(b"", rest);
            }
            (b"777", (b"notify", Some(message))) => {
                let (title, body) = split_part(message);
                self.notify(title, body.unwrap_or_default());
            }
            (b"7501", (b"?", None)) => self.answer_status_query(bell_terminated),
            (b"7501", _) if string.len() <= status::LONGEST => {
                self.statuses.report(rest);
                self.status_changed();
            }
            (b"7577", _) if self.resume_reports && rest != b"?" => {
                self.push_event(Event::Resume(rest.to_vec()));
            }
            (b"7", _) => {
                if let Some((host, path)) = osc::file_uri(rest) {
                    self.push_event(Event::WorkingDirectory { host, path });
                }
            }
            (b"1337", _) => {
                self.graphics.iterm_start(rest);
                self.end_iterm(false);
            }
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, byte: u8) {
        self.end_text();
        if ignore {
            return;
        }
        let action = char::from(byte);
        let n = count(params, 0);
        match (intermediates, action) {
            ([], '@') => self.insert_cells(n),
            ([], 'A') => self.cursor_up(n),
            ([], 'B') => self.cursor_down(n),
            ([], 'C') => self.set_col(self.cursor.col.saturating_add(n)),
            ([], 'D') => self.set_col(self.cursor.col.saturating_sub(n)),
            ([], 'E') => {
                self.cursor_down(n);
                self.carriage_return();
            }
            ([], 'F') => {
                self.cursor_up(n);
                self.carriage_return();
            }
            ([], 'G' | '`') => self.set_col(n - 1),
            ([], 'H' | 'f') => self.goto(n - 1, count(params, 1) - 1),
            ([], 'I') => self.tab_forward(n),
            ([] | [b'?'], 'J') => self.erase_display(params.get(0)),
            ([] | [b'?'], 'K') => self.erase_line(params.get(0)),
            ([], 'L') => self.insert_lines(n),
            ([], 'M') => self.delete_lines(n),
            ([], 'P') => self.delete_cells(n),
            ([], 'S') if params.len() == 1 => self.scroll_up(n),
            ([], 'T') if params.len() == 1 => self.scroll_down(n),
            ([], 'X') => self.erase_chars(n),
            ([], 'Z') => self.tab_backward(n),
            ([], 'a') => self.set_col(self.cursor.col.saturating_add(n)),
            ([], 'b') => self.repeat(n),
            ([], 'c') if params.get(0) == 0 => self.reply(format_args!("\x1b[?62;22;52c")),
            ([b'>'], 'c') if params.get(0) == 0 => self.reply(format_args!("\x1b[>1;0;0c")),
            ([b'='], 'c') if params.get(0) == 0 => {
                self.reply(format_args!("\x1bP!|00000000\x1b\\"));
            }
            ([], 'd') => self.set_row(n - 1),
            ([], 'e') => {
                let (top, _) = self.origin_bounds();
                self.set_row(self.cursor.row.saturating_sub(top).saturating_add(n));
            }
            ([], 'g') => self.clear_tabs(params.get(0)),
            ([], 'h') => self.set_ansi_modes(params, true),
            ([], 'l') => self.set_ansi_modes(params, false),
            ([b'?'], 'h') => self.set_dec_modes(params, true),
            ([b'?'], 'l') => self.set_dec_modes(params, false),
            ([b'?'], 's') => self.save_dec_modes(params),
            ([b'?'], 'r') => self.restore_dec_modes(params),
            ([b'$'], 'p') => self.report_mode(false, params.get(0)),
            ([b'?', b'$'], 'p') => self.report_mode(true, params.get(0)),
            ([], 'm') => self.sgr(params),
            ([b'>'], 'm') => self.set_key_modifiers(params),
            ([b'>'], 'n') => self.keys.other_keys = false,
            ([b'?'], 'm') if params.get(0) == 4 => {
                let level = if self.keys.other_keys { 2 } else { 1 };
                self.reply(format_args!("\x1b[>4;{level}m"));
            }
            ([], 'n') => self.device_status(params.get(0)),
            ([b'?'], 'n') if params.get(0) == 996 => self.report_scheme(),
            ([], 'r') => self.set_margins(params.get(0), params.get(1)),
            ([], 't') => self.report_size(params),
            ([], 's') => self.save_cursor(),
            ([], 'u') => self.restore_cursor(),
            ([b'?'], 'u') => {
                let flags = self.kitty().current();
                self.reply(format_args!("\x1b[?{flags}u"));
            }
            ([b'='], 'u') => {
                let mode = if params.len() > 1 { params.get(1) } else { 1 };
                self.kitty_mut().set(params.get(0), mode);
            }
            ([b'>'], 'u') => {
                let flags = if params.len() == 1 { params.get(0) } else { 0 };
                self.kitty_mut().push(flags);
            }
            ([b'<'], 'u') => {
                let n = if params.len() == 1 {
                    count(params, 0)
                } else {
                    1
                };
                self.kitty_mut().pop(n);
            }
            ([b' '], 'q') => self.set_cursor_style(params.get(0)),
            ([b'>'], 'q') if params.get(0) == 0 => {
                self.reply(format_args!(
                    "\x1bP>|rappel {}\x1b\\",
                    env!("CARGO_PKG_VERSION")
                ));
            }
            ([b' '], 'k') => self.select_direction(params.get(0)),
            ([b'!'], 'p') => self.soft_reset(),
            ([b'?'], 'W') if params.get(0) == 5 => self.tabs = default_tabs(self.cols),
            ([], 'x') => self.terminal_parameters(params.get(0)),
            _ => {}
        }
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], ignore: bool, byte: u8) {
        self.end_text();
        if ignore {
            return;
        }
        match (intermediates, byte) {
            ([], b'7') => self.save_cursor(),
            ([], b'8') => self.restore_cursor(),
            ([], b'D') => {
                self.index();
                self.apply_bidi(true, true);
            }
            ([], b'E') => {
                self.index();
                self.carriage_return();
                self.apply_bidi(true, true);
            }
            ([], b'H') => self.tabs[self.cursor.col] = true,
            ([], b'M') => self.reverse_index(),
            ([], b'c') => self.reset(),
            ([], b'=') => self.keys.keypad = true,
            ([], b'>') => self.keys.keypad = false,
            ([b'#'], b'8') => self.alignment_test(),
            ([], b'n') => self.cursor.gl = 2,
            ([], b'o') => self.cursor.gl = 3,
            ([], b'N') => self.cursor.single = Some(2),
            ([], b'O') => self.cursor.single = Some(3),
            ([slot @ b'('..=b'+'], byte) => {
                if let Some(charset) = Charset::from_final(byte) {
                    self.cursor.charsets[usize::from(slot - b'(')] = charset;
                }
            }
            _ => {}
        }
    }
}

fn columns(selection: &Selection, line: u64, cols: usize) -> Option<Range<u16>> {
    let columns = selection.columns(line, cols)?;
    Some(to_u16(columns.start)..to_u16(columns.end))
}

fn clamp(cursor: Cursor, cols: usize, rows: usize) -> Cursor {
    let col = cursor.col.min(cols - 1);
    Cursor {
        row: cursor.row.min(rows - 1),
        col,
        wrap_next: cursor.wrap_next && col + 1 == cols,
        ..cursor
    }
}

fn default_tabs(cols: usize) -> Vec<bool> {
    (0..cols)
        .map(|col| col > 0 && col.is_multiple_of(TAB_WIDTH))
        .collect()
}

fn dec_default(mode: u16) -> bool {
    matches!(mode, 7 | 25 | 1007 | 1035 | 1243 | 2027)
}

fn add_line_feeds(out: &mut Vec<u8>, start: usize) {
    let mut at = start;
    while let Some(cr) = out[at..].iter().position(|&byte| byte == b'\r') {
        at += cr + 1;
        out.insert(at, b'\n');
        at += 1;
    }
}

fn row_marks(lines: &Lines<'_>, line: u64) -> [Option<(Pos, bool)>; 2] {
    let Some(row) = lines.row(line) else {
        return [None, None];
    };
    let RowMarks { prompt, output, .. } = row.marks;
    let at = |col: u16| Pos {
        line,
        col: usize::from(col),
    };
    let output = output.map(|col| (at(col), true));
    let prompt = prompt.map(|col| (at(col), false));
    match (output, prompt) {
        (Some((start, _)), Some((end, _))) if end < start => [prompt, output],
        _ => [output, prompt],
    }
}

fn to_u16(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

fn printable(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

fn split_part(bytes: &[u8]) -> (&[u8], Option<&[u8]>) {
    match bytes.iter().position(|&byte| byte == b';') {
        Some(at) => (&bytes[..at], Some(&bytes[at + 1..])),
        None => (bytes, None),
    }
}

fn count(params: &Params, i: usize) -> usize {
    usize::from(params.get(i).max(1))
}

fn indexed(index: u16) -> Color {
    u8::try_from(index).map_or(Color::Default, Color::Indexed)
}

fn underline(style: Option<u16>) -> Option<Underline> {
    match style {
        None | Some(1) => Some(Underline::Single),
        Some(0) => Some(Underline::None),
        Some(2) => Some(Underline::Double),
        Some(3) => Some(Underline::Curly),
        Some(4) => Some(Underline::Dotted),
        Some(5) => Some(Underline::Dashed),
        Some(_) => None,
    }
}

#[inline(always)]
fn extended_color<'a>(param: &[u16], iter: &mut impl Iterator<Item = &'a [u16]>) -> Option<Color> {
    if param.len() > 1 {
        return match param[1] {
            5 => Some(Color::Indexed(u8::try_from(*param.get(2)?).ok()?)),
            2 if param.len() >= 6 => rgb(&param[3..6]),
            2 => rgb(param.get(2..5)?),
            _ => None,
        };
    }
    match *iter.next()?.first()? {
        5 => Some(Color::Indexed(u8::try_from(*iter.next()?.first()?).ok()?)),
        2 => {
            let r = *iter.next()?.first()?;
            let g = *iter.next()?.first()?;
            let b = *iter.next()?.first()?;
            rgb(&[r, g, b])
        }
        _ => None,
    }
}

fn rgb(values: &[u16]) -> Option<Color> {
    let [r, g, b] = values else {
        return None;
    };
    Some(Color::Rgb(
        u8::try_from(*r).ok()?,
        u8::try_from(*g).ok()?,
        u8::try_from(*b).ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::Terminal;

    // Exercises the memory of the table of joined text: ED 3 drops the text
    // of the rows that it clears at once, without waiting for the table to
    // outgrow its limit.
    // Simulates accented lines scrolled off, then `clear`, which sends ED 3.
    #[test]
    fn ed_3_drops_the_joined_text_of_the_scrollback() {
        let mut term = Terminal::new(10, 2);
        // Scroll ten lines with an accented e into the scrollback.
        for _ in 0..10 {
            term.advance("e\u{301}\r\n".as_bytes());
        }
        assert!(term.state.clusters.size() > 0);
        // Clear the screen and the scrollback.
        term.advance(b"\x1b[H\x1b[2J\x1b[3J");
        assert_eq!(term.state.clusters.size(), 0);
    }
}
