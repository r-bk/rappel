use std::{
    fmt::Display,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Read, Write},
    net::TcpStream,
    os::unix::net::UnixStream,
    path::Path,
    thread,
    time::Duration,
};

use serde_json::{Value, json};

use super::{VNC, expect_running};

const TIMEOUT: Duration = Duration::from_secs(20);
const PAUSE: Duration = Duration::from_millis(40);
const AXIS_MAX: u32 = 32767;
const PIXEL_FORMAT: [u8; 20] = [
    0, 0, 0, 0, 32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 0, 8, 16, 0, 0, 0,
];
const RAW_ENCODING: [u8; 8] = [2, 0, 0, 1, 0, 0, 0, 0];

#[derive(Clone, Debug, PartialEq)]
enum Event {
    Key(String, bool),
    Button(&'static str, bool),
    Move(u32, u32),
}

impl Event {
    fn json(&self, (width, height): (u16, u16)) -> Vec<Value> {
        let axis = |name: &str, at: u32, size: u16| {
            let last = u32::from(size).saturating_sub(1).max(1);
            let value = at.min(last) * AXIS_MAX / last;
            json!({"type": "abs", "data": {"axis": name, "value": value}})
        };
        match self {
            Event::Key(code, down) => vec![json!({
                "type": "key",
                "data": {"down": down, "key": {"type": "qcode", "data": code}},
            })],
            Event::Button(name, down) => {
                vec![json!({"type": "btn", "data": {"down": down, "button": name}})]
            }
            Event::Move(x, y) => vec![axis("x", *x, width), axis("y", *y, height)],
        }
    }
}

pub fn input(socket: &Path, args: &[&str]) -> Result<(), String> {
    let steps = steps(args)?;
    let size = Vnc::connect()?.size;
    let mut qmp = Qmp::connect(socket)?;
    for step in steps {
        let events: Vec<Value> = step.iter().flat_map(|event| event.json(size)).collect();
        qmp.run("input-send-event", json!({"events": events}))?;
        thread::sleep(PAUSE);
    }
    Ok(())
}

pub fn clients(socket: &Path) -> Result<(), String> {
    let vnc = Qmp::connect(socket)?.run("query-vnc", json!({}))?;
    for client in vnc["clients"].as_array().into_iter().flatten() {
        println!(
            "{}:{}",
            client["host"].as_str().unwrap_or_default(),
            client["service"].as_str().unwrap_or_default()
        );
    }
    Ok(())
}

pub fn shot(path: &Path) -> Result<(), String> {
    let mut vnc = Vnc::connect()?;
    let pixels = vnc.pixels()?;
    let (width, height) = vnc.size;
    let failed = |err: &dyn Display| format!("cannot write {}: {err}", path.display());
    let file = File::create(path).map_err(|err| failed(&err))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), u32::from(width), u32::from(height));
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| {
            writer.write_image_data(&pixels)?;
            writer.finish()
        })
        .map_err(|err| failed(&err))
}

fn steps(args: &[&str]) -> Result<Vec<Vec<Event>>, String> {
    let at = |x: &str, y: &str| Ok::<_, String>(vec![Event::Move(number(x)?, number(y)?)]);
    let button = |name, down| vec![Event::Button(name, down)];
    let click = |name| [button(name, true), button(name, false)];
    Ok(match args {
        ["key", combos @ ..] if !combos.is_empty() => combos
            .iter()
            .flat_map(|combo| press(&combo.split('+').collect::<Vec<_>>()))
            .collect(),
        ["down", keys @ ..] if !keys.is_empty() => vec![hold(keys, true)],
        ["up", keys @ ..] if !keys.is_empty() => vec![hold(keys, false)],
        ["type", words @ ..] if !words.is_empty() => {
            let mut steps = Vec::new();
            for char in words.join(" ").chars() {
                let (code, shift) = stroke(char)
                    .ok_or_else(|| format!("no key of a US keyboard types {char:?}"))?;
                steps.extend(match shift {
                    true => press(&["shift", &code]),
                    false => press(&[&code]),
                });
            }
            steps
        }
        ["move", x, y] => vec![at(x, y)?],
        ["click", x, y] => [vec![at(x, y)?], click("left").to_vec()].concat(),
        ["double", x, y] => [
            vec![at(x, y)?],
            click("left").to_vec(),
            click("left").to_vec(),
        ]
        .concat(),
        ["right", x, y] => [vec![at(x, y)?], click("right").to_vec()].concat(),
        ["drag", x, y, to_x, to_y] => vec![
            at(x, y)?,
            button("left", true),
            at(to_x, to_y)?,
            button("left", false),
        ],
        ["scroll", "up", count] => vec![click("wheel-up"); number(count)? as usize].concat(),
        ["scroll", "down", count] => vec![click("wheel-down"); number(count)? as usize].concat(),
        _ => return Err(super::USAGE.to_string()),
    })
}

fn press(keys: &[&str]) -> [Vec<Event>; 2] {
    let mut release = hold(keys, false);
    release.reverse();
    [hold(keys, true), release]
}

fn hold(keys: &[&str], down: bool) -> Vec<Event> {
    keys.iter()
        .map(|key| Event::Key(key.to_string(), down))
        .collect()
}

fn number(text: &str) -> Result<u32, String> {
    text.parse().map_err(|err| format!("{text}: {err}"))
}

fn stroke(char: char) -> Option<(String, bool)> {
    const SYMBOLS: [(char, char, &str); 21] = [
        ('1', '!', "1"),
        ('2', '@', "2"),
        ('3', '#', "3"),
        ('4', '$', "4"),
        ('5', '%', "5"),
        ('6', '^', "6"),
        ('7', '&', "7"),
        ('8', '*', "8"),
        ('9', '(', "9"),
        ('0', ')', "0"),
        ('-', '_', "minus"),
        ('=', '+', "equal"),
        ('[', '{', "bracket_left"),
        (']', '}', "bracket_right"),
        (';', ':', "semicolon"),
        ('\'', '"', "apostrophe"),
        ('`', '~', "grave_accent"),
        ('\\', '|', "backslash"),
        (',', '<', "comma"),
        ('.', '>', "dot"),
        ('/', '?', "slash"),
    ];
    match char {
        ' ' => Some(("spc".to_string(), false)),
        '\n' => Some(("ret".to_string(), false)),
        '\t' => Some(("tab".to_string(), false)),
        'a'..='z' | 'A'..='Z' => Some((
            char.to_ascii_lowercase().to_string(),
            char.is_ascii_uppercase(),
        )),
        _ => SYMBOLS
            .iter()
            .find(|(plain, shifted, _)| [*plain, *shifted].contains(&char))
            .map(|(_, shifted, code)| (code.to_string(), *shifted == char)),
    }
}

struct Qmp<S> {
    stream: BufReader<S>,
}

impl Qmp<UnixStream> {
    fn connect(socket: &Path) -> Result<Self, String> {
        let stream = UnixStream::connect(socket)
            .and_then(|stream| {
                stream.set_read_timeout(Some(TIMEOUT))?;
                Ok(stream)
            })
            .map_err(|err| format!("cannot reach the VM at {}: {err}", socket.display()))?;
        Self::open(stream)
    }
}

impl<S: Read + Write> Qmp<S> {
    fn open(stream: S) -> Result<Self, String> {
        let mut qmp = Self {
            stream: BufReader::new(stream),
        };
        qmp.read()?;
        qmp.run("qmp_capabilities", json!({}))?;
        Ok(qmp)
    }

    fn read(&mut self) -> Result<Value, String> {
        let mut line = String::new();
        self.stream
            .read_line(&mut line)
            .map_err(|err| format!("cannot read from QEMU: {err}"))?;
        serde_json::from_str(&line).map_err(|err| format!("cannot read QEMU's reply: {err}"))
    }

    fn run(&mut self, name: &str, arguments: Value) -> Result<Value, String> {
        let command = json!({"execute": name, "arguments": arguments});
        writeln!(self.stream.get_mut(), "{command}")
            .map_err(|err| format!("cannot write to QEMU: {err}"))?;
        loop {
            let mut reply = self.read()?;
            if let Some(error) = reply.get("error") {
                return Err(format!(
                    "{name}: {}",
                    error["desc"].as_str().unwrap_or_default()
                ));
            }
            if reply.get("return").is_some() {
                return Ok(reply["return"].take());
            }
        }
    }
}

struct Vnc<S> {
    stream: S,
    size: (u16, u16),
}

impl Vnc<TcpStream> {
    fn connect() -> Result<Self, String> {
        expect_running()?;
        let stream = TcpStream::connect(VNC)
            .and_then(|stream| {
                stream.set_read_timeout(Some(TIMEOUT))?;
                Ok(stream)
            })
            .map_err(|err| format!("cannot reach the screen of the VM: {err}"))?;
        Self::open(stream)
    }
}

impl<S: Read + Write> Vnc<S> {
    fn open(stream: S) -> Result<Self, String> {
        let mut vnc = Self {
            stream,
            size: (0, 0),
        };
        vnc.read(12)?;
        vnc.write(b"RFB 003.008\n")?;
        let types = vnc.read(1)?[0];
        vnc.read(types.into())?;
        vnc.write(&[1])?;
        vnc.read(4)?;
        vnc.write(&[1])?;
        vnc.size = (vnc.read_u16()?, vnc.read_u16()?);
        vnc.read(16)?;
        let name = vnc.read_u32()?;
        vnc.read(name as usize)?;
        Ok(vnc)
    }

    fn pixels(&mut self) -> Result<Vec<u8>, String> {
        let (width, height) = (usize::from(self.size.0), usize::from(self.size.1));
        self.write(&PIXEL_FORMAT)?;
        self.write(&RAW_ENCODING)?;
        let mut request = vec![3, 0, 0, 0, 0, 0];
        request.extend(self.size.0.to_be_bytes());
        request.extend(self.size.1.to_be_bytes());
        self.write(&request)?;
        let mut pixels = vec![0; width * height * 3];
        let mut left = width * height;
        while left > 0 {
            match self.read(1)?[0] {
                0 => {
                    self.read(1)?;
                    for _ in 0..self.read_u16()? {
                        left = left.saturating_sub(self.read_rectangle(&mut pixels)?);
                    }
                }
                2 => {}
                3 => {
                    self.read(3)?;
                    let text = self.read_u32()?;
                    self.read(text as usize)?;
                }
                kind => return Err(format!("the screen of the VM sent message {kind}")),
            }
        }
        Ok(pixels)
    }

    fn read_rectangle(&mut self, pixels: &mut [u8]) -> Result<usize, String> {
        let mut field = || self.read_u16().map(usize::from);
        let (x, y, width, height) = (field()?, field()?, field()?, field()?);
        let encoding = self.read_u32()?;
        let stride = usize::from(self.size.0);
        if encoding != 0 || x + width > stride || y + height > usize::from(self.size.1) {
            return Err("the screen of the VM changed its size; try again".to_string());
        }
        let data = self.read(width * height * 4)?;
        for (index, pixel) in data.as_chunks::<4>().0.iter().enumerate() {
            let at = ((y + index / width) * stride + x + index % width) * 3;
            pixels[at..at + 3].copy_from_slice(&pixel[..3]);
        }
        Ok(width * height)
    }

    fn read(&mut self, count: usize) -> Result<Vec<u8>, String> {
        let mut data = vec![0; count];
        self.stream
            .read_exact(&mut data)
            .map_err(|err| format!("cannot read the screen of the VM: {err}"))?;
        Ok(data)
    }

    fn read_u16(&mut self) -> Result<u16, String> {
        self.read(2)
            .map(|data| u16::from_be_bytes([data[0], data[1]]))
    }

    fn read_u32(&mut self) -> Result<u32, String> {
        self.read(4)
            .map(|data| u32::from_be_bytes([data[0], data[1], data[2], data[3]]))
    }

    fn write(&mut self, data: &[u8]) -> Result<(), String> {
        self.stream
            .write_all(data)
            .map_err(|err| format!("cannot write to the screen of the VM: {err}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: &str, down: bool) -> Event {
        Event::Key(code.to_string(), down)
    }

    // Exercises the key events of a combination.
    // Simulates `key ctrl+shift+t`, as a user holds the modifiers around
    // the key.
    #[test]
    fn holds_the_modifiers_around_the_key() {
        // All presses go to QEMU in one step, so a key it does not know
        // leaves no modifier held, and the releases follow in reverse.
        assert_eq!(
            steps(&["key", "ctrl+t"]).unwrap(),
            [
                vec![key("ctrl", true), key("t", true)],
                vec![key("t", false), key("ctrl", false)],
            ]
        );
        // down holds the keys until up releases them, as for Alt+Tab.
        assert_eq!(steps(&["down", "alt"]).unwrap(), [[key("alt", true)]]);
        assert_eq!(steps(&["up", "alt"]).unwrap(), [[key("alt", false)]]);
    }

    // Exercises typing a text.
    // Simulates a command line with a capital, a symbol above a digit, a
    // space between two arguments and the Enter key.
    #[test]
    fn types_with_the_keys_of_a_us_keyboard() {
        // Each character maps to its key, with Shift where it needs it.
        let typed: Vec<(String, bool)> = "aZ$ -\n".chars().filter_map(stroke).collect();
        let typed: Vec<(&str, bool)> = typed
            .iter()
            .map(|(code, on)| (code.as_str(), *on))
            .collect();
        assert_eq!(
            typed,
            [
                ("a", false),
                ("z", true),
                ("4", true),
                ("spc", false),
                ("minus", false),
                ("ret", false),
            ]
        );
        // The words of the command line are typed with a space between.
        assert_eq!(steps(&["type", "a", "b"]), steps(&["type", "a b"]));
        // Every printable ASCII character has a key, and others are errors.
        assert!((' '..='~').all(|char| stroke(char).is_some()));
        assert!(steps(&["type", "\u{e9}"]).is_err());
    }

    // Exercises the pointer commands.
    // Simulates a drag, a double click and a turn of the wheel.
    #[test]
    fn moves_the_pointer_before_the_button() {
        let (press, release) = (
            vec![Event::Button("left", true)],
            vec![Event::Button("left", false)],
        );
        // A drag moves while the button is held.
        assert_eq!(
            steps(&["drag", "1", "2", "3", "4"]).unwrap(),
            [
                vec![Event::Move(1, 2)],
                press.clone(),
                vec![Event::Move(3, 4)],
                release.clone(),
            ]
        );
        // A double click presses the button twice at one place.
        assert_eq!(
            steps(&["double", "1", "2"]).unwrap(),
            [
                vec![Event::Move(1, 2)],
                press.clone(),
                release.clone(),
                press,
                release,
            ]
        );
        // Each notch of the wheel is a press and a release.
        assert_eq!(steps(&["scroll", "down", "3"]).unwrap().len(), 6);
        // A place that is no number, and an unknown command, are errors.
        assert!(steps(&["click", "1", "x"]).is_err());
        assert!(steps(&["tap", "1", "2"]).is_err());
    }

    // Exercises the coordinates that QEMU gets.
    // Simulates the corners of a full HD screen and a place outside of it.
    #[test]
    fn maps_pixels_to_the_range_of_the_tablet() {
        let values = |x, y| -> Vec<u64> {
            Event::Move(x, y)
                .json((1920, 1080))
                .iter()
                .filter_map(|event| event["data"]["value"].as_u64())
                .collect()
        };
        // The corners of the screen are the ends of the range.
        assert_eq!(values(0, 0), [0, 0]);
        assert_eq!(values(1919, 1079), [32767, 32767]);
        // A place outside of the screen ends up on its edge.
        assert_eq!(values(5000, 0), [32767, 0]);
    }

    const HELLO: &[u8] = b"RFB 003.008\n\x01\x01\0\0\0\0";

    fn screen(width: u8, height: u8, messages: &[&[u8]]) -> Vec<u8> {
        let mut sent = HELLO.to_vec();
        sent.extend([0, width, 0, height]);
        sent.extend([0; 16]);
        sent.extend(b"\0\0\0\x04QEMU");
        sent.extend(messages.concat());
        sent
    }

    fn vnc(sent: &[u8]) -> (Result<Vnc<UnixStream>, String>, UnixStream) {
        let (mut server, client) = UnixStream::pair().unwrap();
        server.write_all(sent).unwrap();
        server.shutdown(std::net::Shutdown::Write).unwrap();
        (Vnc::open(client), server)
    }

    // Exercises reading the screen over VNC.
    // Simulates a server with a 2x2 screen that rings the bell, sends its
    // clipboard, and then the screen as two rectangles in two updates.
    #[test]
    fn reads_the_screen_from_its_rectangles() {
        let left = [
            &[0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 2, 0, 0, 0, 0][..],
            &[1, 2, 3, 0, 4, 5, 6, 0],
        ]
        .concat();
        let right = [
            &[0, 0, 0, 1, 0, 1, 0, 0, 0, 1, 0, 2, 0, 0, 0, 0][..],
            &[7, 8, 9, 0, 10, 11, 12, 0],
        ]
        .concat();
        let clipboard = b"\x03\0\0\0\0\0\0\x02hi";
        let (vnc, mut server) = vnc(&screen(2, 2, &[&[2], clipboard, &left, &right]));
        let mut vnc = vnc.unwrap();
        // The size comes with the handshake.
        assert_eq!(vnc.size, (2, 2));
        // The rows hold the pixels of both rectangles, without the unused
        // fourth byte.
        assert_eq!(
            vnc.pixels().unwrap(),
            [1, 2, 3, 7, 8, 9, 4, 5, 6, 10, 11, 12]
        );
        // The client asked for the whole screen in its last message.
        drop(vnc);
        let mut asked = Vec::new();
        server.read_to_end(&mut asked).unwrap();
        assert!(asked.ends_with(&[3, 0, 0, 0, 0, 0, 0, 2, 0, 2]));
    }

    // Exercises screens that cannot be read.
    // Simulates a server that sends a rectangle outside of the screen, one
    // that sends an unknown message, and one that hangs up.
    #[test]
    fn rejects_what_does_not_fit_the_screen() {
        let outside = [0, 0, 0, 1, 0, 1, 0, 0, 0, 2, 0, 1, 0, 0, 0, 0];
        for messages in [&outside[..], &[9], &[]] {
            let (vnc, _server) = vnc(&screen(2, 2, &[messages]));
            assert!(vnc.unwrap().pixels().is_err());
        }
        // A server that hangs up in the handshake is an error too.
        assert!(vnc(&HELLO[..6]).0.is_err());
    }

    // Exercises the commands to QEMU.
    // Simulates a QEMU that greets, sends an event before its reply, and
    // refuses the next command.
    #[test]
    fn waits_for_the_reply_of_qemu() {
        let (mut server, client) = UnixStream::pair().unwrap();
        server
            .write_all(
                b"{\"QMP\": {}}\n{\"return\": {}}\n{\"event\": \"RESUME\"}\n\
                  {\"return\": {\"clients\": []}}\n{\"error\": {\"desc\": \"no\"}}\n",
            )
            .unwrap();
        let mut qmp = Qmp::open(client).unwrap();
        // The event is skipped, and the value of the reply returned.
        assert_eq!(
            qmp.run("query-vnc", json!({})).unwrap(),
            json!({"clients": []})
        );
        // An error names the command and what QEMU says.
        assert_eq!(qmp.run("bad", json!({})).unwrap_err(), "bad: no");
        // Each command went out on a line of its own.
        drop(qmp);
        let mut sent = String::new();
        server.read_to_string(&mut sent).unwrap();
        let sent: Vec<Value> = sent
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(sent[1], json!({"execute": "query-vnc", "arguments": {}}));
        assert_eq!(sent.len(), 3);
    }
}
