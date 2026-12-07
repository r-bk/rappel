use std::io::Write;

use flate2::{Compression, write::ZlibEncoder};
use rappel_vt::{ImageRect, Snapshot, Terminal};

const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(data: &[u8]) -> String {
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let mut bytes = [0; 3];
        bytes[..chunk.len()].copy_from_slice(chunk);
        let value = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[(value >> (18 - 6 * i) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    png_of(png::ColorType::Rgba, width, height, rgba)
}

fn png_of(color: png::ColorType, width: u32, height: u32, data: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(data).unwrap();
    writer.finish().unwrap();
    bytes
}

fn zlib(data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

fn command(control: &str, payload: &[u8]) -> String {
    format!("\x1b_G{control};{}\x1b\\", base64(payload))
}

fn replies(term: &mut Terminal) -> String {
    let mut out = Vec::new();
    term.take_replies(&mut out);
    String::from_utf8(out).unwrap()
}

fn rgb(control: &str, width: usize, height: usize) -> String {
    command(
        &format!("{control},f=24,s={width},v={height}"),
        &vec![0; width * height * 3],
    )
}

fn snapshot(term: &mut Terminal) -> Snapshot {
    let mut snap = Snapshot::default();
    term.snapshot(&mut snap);
    snap
}

fn cells(term: &mut Terminal) -> Vec<ImageRect> {
    snapshot(term)
        .images()
        .iter()
        .map(|image| image.cells)
        .collect()
}

fn sources(term: &mut Terminal) -> Vec<ImageRect> {
    snapshot(term)
        .images()
        .iter()
        .map(|image| image.source)
        .collect()
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> ImageRect {
    ImageRect {
        x,
        y,
        width,
        height,
    }
}

fn cursor(term: &mut Terminal) -> (u16, u16) {
    let cursor = snapshot(term).cursor();
    (cursor.row, cursor.col)
}

fn placed(cols: u16, rows: u16) -> Terminal {
    let mut term = Terminal::new(cols, rows);
    term.set_cell_size(10, 20);
    term
}

fn decode(term: &mut Terminal) -> usize {
    let mut pending = Vec::new();
    term.take_pending_images(&mut pending);
    let count = pending.len();
    for image in pending {
        term.put_decoded_image(image.decode());
    }
    count
}

// Exercises the query action: the binary decodes the image it carries,
// as for a transmission, the reply comes before the replies to what
// follows it, and nothing is kept.
// Simulates OpenTUI, which sends a query and then DA1 to learn whether the
// terminal supports the protocol, a program that probes for the file
// medium before it falls back to the sequences, and a PNG that does not
// decode.
#[test]
fn a_query_replies_once_decoded_and_keeps_nothing() {
    let mut term = Terminal::new(10, 3);
    // Send OpenTUI's query of one RGB pixel, then DA1: nothing replies
    // before the binary decodes the pixel.
    term.advance(b"\x1b_Gi=31337,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[c");
    assert_eq!(replies(&mut term), "");
    assert_eq!(decode(&mut term), 1);
    assert_eq!(replies(&mut term), "\x1b_Gi=31337;OK\x1b\\\x1b[?62;22;52c");
    // The query left nothing to decode again.
    assert!(!term.has_pending_images());
    // Query for a file: rappel reads none, and says so at once.
    term.advance(command("a=q,i=7,t=f,f=100", b"/tmp/x.png").as_bytes());
    assert_eq!(
        replies(&mut term),
        "\x1b_Gi=7;EINVAL:only the direct transmission medium is supported\x1b\\"
    );
    // A PNG query replies once its image decodes, or fails to.
    let image = png(1, 1, &[1, 2, 3, 255]);
    term.advance(command("a=q,i=8,f=100", &image).as_bytes());
    let mut cut = png(2, 2, &[7; 16]);
    cut.truncate(40);
    term.advance(command("a=q,i=9,f=100", &cut).as_bytes());
    assert_eq!(decode(&mut term), 2);
    assert_eq!(
        replies(&mut term),
        "\x1b_Gi=8;OK\x1b\\\x1b_Gi=9;EINVAL:the image does not decode\x1b\\"
    );
    // A query without an id, which can get no reply, leaves nothing to
    // decode.
    term.advance(command("a=q,f=24,s=1,v=1", &[1, 2, 3]).as_bytes());
    assert!(!term.has_pending_images());
}

// Exercises a transmission in one sequence, in RGB, RGBA and PNG, raw and
// compressed with zlib: the image waits for the binary to decode it, and
// the reply comes once it has.
// Simulates a program that sends images and waits for each OK.
#[test]
fn a_transmission_replies_once_the_image_decodes() {
    let mut term = Terminal::new(10, 3);
    let rgba = [255, 0, 0, 255, 0, 255, 0, 128];
    let cases = [
        command("a=t,i=1,f=24,s=1,v=1", &[1, 2, 3]),
        command("a=t,i=2,f=32,s=2,v=1", &rgba),
        command("a=t,i=3,f=32,s=2,v=1,o=z", &zlib(&rgba)),
        command("a=t,i=4,f=100", &png(2, 1, &rgba)),
        command("a=t,i=5,f=100,o=z", &zlib(&png(2, 1, &rgba))),
    ];
    for (id, case) in (1..).zip(cases) {
        // Send the image: nothing replies before it decodes.
        term.advance(case.as_bytes());
        assert_eq!(replies(&mut term), "", "image {id}");
        // Decode it, as the IO thread does.
        assert_eq!(decode(&mut term), 1, "image {id}");
        assert_eq!(replies(&mut term), format!("\x1b_Gi={id};OK\x1b\\"));
    }
}

// Exercises the order of the replies: those to the sequences after a
// transmission wait until its image decodes, in the order of the
// sequences, and a transmission that replies nothing holds none back.
// Simulates a program that sends two images and then DA1 to learn when
// the terminal has read them, the IO thread decoding the second one first,
// and a program that silences the replies with q=2.
#[test]
fn replies_keep_the_order_of_the_sequences() {
    const DA1: &str = "\x1b[?62;22;52c";
    let mut term = Terminal::new(10, 3);
    // Send two images and DA1: nothing replies before the images decode.
    term.advance(command("a=t,i=1,f=24,s=1,v=1", &[1, 2, 3]).as_bytes());
    term.advance(command("a=t,i=2,f=24,s=1,v=1", &[1, 2, 3]).as_bytes());
    term.advance(b"\x1b[c");
    assert_eq!(replies(&mut term), "");
    // Decode the second image: the first still holds the replies back.
    let mut pending = Vec::new();
    term.take_pending_images(&mut pending);
    let first = pending.remove(0);
    term.put_decoded_image(pending.remove(0).decode());
    assert_eq!(replies(&mut term), "");
    // Decode the first one: the replies come in the order of the sequences.
    term.put_decoded_image(first.decode());
    assert_eq!(
        replies(&mut term),
        format!("\x1b_Gi=1;OK\x1b\\\x1b_Gi=2;OK\x1b\\{DA1}")
    );
    // Send a silent image and DA1: the reply to DA1 comes at once, and the
    // image replies nothing once it decodes.
    term.advance(command("a=t,i=3,f=24,s=1,v=1,q=2", &[1, 2, 3]).as_bytes());
    term.advance(b"\x1b[c");
    assert_eq!(replies(&mut term), DA1);
    assert_eq!(decode(&mut term), 1);
    assert_eq!(replies(&mut term), "");
    // Send an image, DA1, and the same id again: the image it replaces never
    // replies, and lets the reply to DA1 go.
    term.advance(command("a=t,i=4,f=24,s=1,v=1", &[1, 2, 3]).as_bytes());
    term.advance(b"\x1b[c");
    term.advance(command("a=t,i=4,f=24,s=1,v=1,q=2", &[1, 2, 3]).as_bytes());
    assert_eq!(replies(&mut term), DA1);
    assert_eq!(decode(&mut term), 1);
}

// Exercises the decoder: it gives premultiplied RGBA, and an RGB pixel is
// opaque.
// Simulates the IO thread, which hands the pixels to the drawing.
#[test]
fn decoding_gives_premultiplied_rgba() {
    let mut term = Terminal::new(10, 3);
    term.advance(command("i=1,f=32,s=2,v=1", &[200, 100, 50, 128, 1, 2, 3, 0]).as_bytes());
    term.advance(command("i=2,f=24,s=2,v=1", &[10, 20, 30, 40, 50, 60]).as_bytes());
    let gray = png_of(png::ColorType::Grayscale, 1, 2, &[50, 70]);
    term.advance(command("i=3,f=100", &gray).as_bytes());
    let gray_alpha = png_of(png::ColorType::GrayscaleAlpha, 2, 1, &[200, 128, 9, 255]);
    term.advance(command("i=4,f=100", &gray_alpha).as_bytes());
    let mut pending = Vec::new();
    term.take_pending_images(&mut pending);
    let pixels: Vec<_> = pending
        .into_iter()
        .map(|image| image.decode())
        .map(|decoded| decoded.pixels().unwrap().data().to_vec())
        .collect();
    assert_eq!(pixels[0], [100, 50, 25, 128, 0, 0, 0, 0]);
    assert_eq!(pixels[1], [10, 20, 30, 255, 40, 50, 60, 255]);
    assert_eq!(pixels[2], [50, 50, 50, 255, 70, 70, 70, 255]);
    assert_eq!(pixels[3], [100, 100, 100, 128, 9, 9, 9, 255]);
}

// Exercises a transmission in chunks: only the last chunk, with m=0,
// completes the image, a chunk may split a group of four base64 bytes,
// and a later chunk carries only m and q.
// Simulates a program that sends a large image in chunks of at most 4096
// bytes, as the spec asks of remote clients.
#[test]
fn a_transmission_in_chunks_completes_with_the_last() {
    let mut term = Terminal::new(10, 3);
    let rgba: Vec<u8> = (0..64).collect();
    let encoded = base64(&rgba);
    let (first, rest) = encoded.split_at(10);
    let (second, third) = rest.split_at(37);
    // Send three chunks: the first with all the keys.
    term.advance(format!("\x1b_Ga=t,i=9,f=32,s=4,v=4,m=1;{first}\x1b\\").as_bytes());
    term.advance(format!("\x1b_Gm=1;{second}\x1b\\").as_bytes());
    assert!(!term.has_pending_images());
    term.advance(format!("\x1b_Gm=0;{third}\x1b\\").as_bytes());
    // The image is whole, and decodes.
    assert_eq!(decode(&mut term), 1);
    assert_eq!(replies(&mut term), "\x1b_Gi=9;OK\x1b\\");
}

// Exercises the image numbers: rappel picks a free id for an image sent
// with I, and replies with both.
// Simulates a program that shares the screen with others and lets the
// terminal choose its ids.
#[test]
fn an_image_number_gets_a_free_id() {
    let mut term = Terminal::new(10, 3);
    term.advance(command("a=t,i=1,f=24,s=1,v=1", &[1, 2, 3]).as_bytes());
    term.advance(command("a=t,I=13,f=24,s=1,v=1", &[1, 2, 3]).as_bytes());
    assert_eq!(decode(&mut term), 2);
    assert_eq!(
        replies(&mut term),
        "\x1b_Gi=1;OK\x1b\\\x1b_Gi=2,I=13;OK\x1b\\"
    );
}

// Exercises the errors: each comes back with its code, `q=1` silences only
// OK, `q=2` silences the errors too, and a command without an id gets no
// reply at all.
// Simulates programs that send what rappel leaves out, and malformed data.
#[test]
fn errors_reply_with_their_code() {
    let mut term = Terminal::new(10, 3);
    // An id and a number together: the reply names both.
    term.advance(command("a=t,i=1,I=2,f=24,s=1,v=1", &[1, 2, 3]).as_bytes());
    assert_eq!(
        replies(&mut term),
        "\x1b_Gi=1,I=2;EINVAL:an image id and an image number together\x1b\\"
    );
    // Each of the others replies with its error.
    let cases = [
        (
            command("a=t,i=1,f=8,s=1,v=1", &[1]),
            "EINVAL:only the formats 24, 32 and 100 are supported",
        ),
        (
            command("a=t,i=1,t=s,f=24,s=1,v=1", b"name"),
            "EINVAL:only the direct transmission medium is supported",
        ),
        (
            command("a=t,i=1,f=24,s=1,v=1,o=x", &[1, 2, 3]),
            "EINVAL:only zlib compression is supported",
        ),
        (
            command("a=f,i=1,f=24,s=1,v=1", &[1, 2, 3]),
            "EINVAL:the action is not supported",
        ),
        (
            command("a=T,i=1,U=1,f=24,s=1,v=1", &[1, 2, 3]),
            "EINVAL:unicode placeholders are not supported",
        ),
        (
            command("a=T,i=1,P=4,f=24,s=1,v=1", &[1, 2, 3]),
            "EINVAL:relative placements are not supported",
        ),
        (
            command("a=t,i=1,f=24", &[1, 2, 3]),
            "EINVAL:the width and the height are missing",
        ),
        (
            command("a=t,i=1,f=24,s=10001,v=1", &[1, 2, 3]),
            "EINVAL:the image is wider or higher than 10000 pixels",
        ),
        (
            command("a=t,i=1,f=24,s=2,v=1", &[1, 2, 3]),
            "EINVAL:the data is shorter than the image",
        ),
        (
            command("a=t,i=1,f=100", b"not a png"),
            "EINVAL:the data is not a PNG image",
        ),
        (
            "\x1b_Ga=t,i=1,f=24,s=1,v=1;A$AA\x1b\\".to_owned(),
            "EINVAL:the payload is not base64",
        ),
        (
            command("a=t,i=1,f=24,s=one,v=1", &[1, 2, 3]),
            "EINVAL:a key or its value is not valid",
        ),
        (
            command("a=t,i=1,f=24,s,v=1", &[1, 2, 3]),
            "EINVAL:a key or its value is not valid",
        ),
    ];
    for (case, error) in cases {
        term.advance(case.as_bytes());
        assert_eq!(
            replies(&mut term),
            format!("\x1b_Gi=1;{error}\x1b\\"),
            "{case:?}"
        );
    }
    assert!(!term.has_pending_images());
    // q=1 keeps the errors and drops OK.
    term.advance(command("a=q,i=1,q=1,f=24,s=1,v=1", &[1, 2, 3]).as_bytes());
    term.advance(command("a=q,i=2,q=1,f=24", &[1, 2, 3]).as_bytes());
    assert_eq!(decode(&mut term), 1);
    assert_eq!(
        replies(&mut term),
        "\x1b_Gi=2;EINVAL:the width and the height are missing\x1b\\"
    );
    // q=2 drops both, and so does a command without an id.
    term.advance(command("a=q,i=2,q=2,f=24", &[1, 2, 3]).as_bytes());
    term.advance(command("a=q,f=24", &[1, 2, 3]).as_bytes());
    assert_eq!(replies(&mut term), "");
}

// Exercises an image that passes every check at once but does not decode:
// the error comes once the binary has tried, and the image is dropped.
// Simulates a PNG cut short in transit.
#[test]
fn an_image_that_does_not_decode_replies_an_error() {
    let mut term = Terminal::new(10, 3);
    let mut image = png(2, 2, &[7; 16]);
    image.truncate(40);
    term.advance(command("a=t,i=3,f=100", &image).as_bytes());
    assert_eq!(decode(&mut term), 1);
    assert_eq!(
        replies(&mut term),
        "\x1b_Gi=3;EINVAL:the image does not decode\x1b\\"
    );
}

// Exercises the ends of a transmission: CAN drops the command, a delete
// drops an unfinished transmission in chunks, and a new image with the id
// of a waiting one takes its place.
// Simulates a program interrupted while it sends, and one that sends an
// image again before the first was decoded.
#[test]
fn a_cut_transmission_is_dropped() {
    let mut term = Terminal::new(10, 3);
    // CAN cuts a whole transmission.
    term.advance(b"\x1b_Ga=t,i=1,f=24,s=1,v=1;AQID\x18");
    assert!(!term.has_pending_images());
    // A delete ends a transmission in chunks, whose next chunk then
    // starts nothing.
    term.advance(b"\x1b_Ga=t,i=2,f=24,s=1,v=1,m=1;AQ\x1b\\\x1b_Ga=d\x1b\\\x1b_Gm=0;ID\x1b\\");
    assert!(!term.has_pending_images());
    // The same id twice keeps only the second image.
    term.advance(command("a=t,i=4,f=24,s=1,v=1", &[1, 2, 3]).as_bytes());
    term.advance(command("a=t,i=4,f=24,s=1,v=1", &[4, 5, 6]).as_bytes());
    assert_eq!(decode(&mut term), 1);
    assert_eq!(replies(&mut term), "\x1b_Gi=4;OK\x1b\\");
    // A query after a transmission in chunks that never ended drops it,
    // and replies.
    term.advance(b"\x1b_Ga=t,i=5,f=24,s=1,v=1,m=1;AQ\x1b\\");
    term.advance(b"\x1b_Gi=31337,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\");
    assert_eq!(decode(&mut term), 1);
    assert_eq!(replies(&mut term), "\x1b_Gi=31337;OK\x1b\\");
    // A transmission continues it, as in kitty and Ghostty, and a later
    // chunk that sets q silences the reply.
    term.advance(b"\x1b_Ga=t,i=6,f=24,s=1,v=1,m=1;AQ\x1b\\");
    term.advance(b"\x1b_Ga=t,i=7,q=1;ID\x1b\\");
    assert_eq!(decode(&mut term), 1);
    assert_eq!(replies(&mut term), "");
}

// Exercises the quota on the count of images: each image costs 4 KiB on
// top of its pixels, so tiny images do not pass the quota by their number.
// Simulates a program that sends one more 1x1 image than 128 MiB holds at
// 4 KiB and 4 bytes each.
#[test]
fn the_quota_counts_a_cost_for_each_image() {
    let mut term = Terminal::new(10, 3);
    let fit = (128 << 20) / (4096 + 4);
    // Send the images without ids, which get no reply.
    let image = command("a=t,f=32,s=1,v=1", &[1, 2, 3, 4]);
    let output = image.repeat(fit + 1);
    term.advance(output.as_bytes());
    // The last one pushed the first out, with the data that waited for it.
    let mut pending = Vec::new();
    term.take_pending_images(&mut pending);
    assert_eq!(pending.len(), fit);
}

// Exercises the cost of a placement in the quota: a placement past it
// pushes out an image without a placement, and once the image it shows is
// the only one left, a placement past it gets ENOSPC.
// Simulates a program that places one small image again and again without
// deleting the old placements.
#[test]
fn the_quota_counts_a_cost_for_each_placement() {
    let mut term = placed(10, 3);
    let (image, placement) = (4 + (4 << 10), 4 << 10);
    let place = |id: u32| format!("\x1b_Ga=p,i={id},q=1,C=1\x1b\\");
    // Keep two images of one pixel, and fill the quota with placements of
    // the first.
    term.advance(b"\x1b_Ga=t,i=1,f=32,s=1,v=1,q=1;AAAAAA==\x1b\\");
    term.advance(b"\x1b_Ga=t,i=2,f=32,s=1,v=1,q=1;AAAAAA==\x1b\\");
    decode(&mut term);
    let fit = ((128 << 20) - 2 * image) / placement;
    term.advance(place(1).repeat(fit).as_bytes());
    assert_eq!(replies(&mut term), "");
    // One more pushes out the second image, which has no placement.
    term.advance(place(1).as_bytes());
    term.advance(place(2).as_bytes());
    let missing = "ENOENT:no image has this id or number";
    assert_eq!(replies(&mut term), format!("\x1b_Gi=2;{missing}\x1b\\"));
    // With only the first image left, the next placement gets ENOSPC.
    term.advance(place(1).as_bytes());
    let full = "ENOSPC:the image and its placements pass the quota";
    assert_eq!(replies(&mut term), format!("\x1b_Gi=1;{full}\x1b\\"));
    // Deleting its placements makes room again.
    term.advance(b"\x1b_Ga=d,d=i,i=1\x1b\\");
    term.advance(place(1).as_bytes());
    assert_eq!(replies(&mut term), "");
}

// Exercises the resets: RIS drops every image, and entering the alternate
// screen with 1049 drops the images of that screen.
// Simulates a program that resets the terminal, and a full-screen program
// that starts while an image waits to be decoded.
#[test]
fn resets_drop_the_images() {
    let mut term = Terminal::new(10, 3);
    term.advance(command("a=t,i=1,f=24,s=1,v=1", &[1, 2, 3]).as_bytes());
    term.advance(b"\x1bc");
    assert!(!term.has_pending_images());
    term.advance(b"\x1b[?1049h");
    term.advance(command("a=t,i=1,f=24,s=1,v=1", &[1, 2, 3]).as_bytes());
    term.advance(b"\x1b[?1049l\x1b[?1049h");
    assert!(!term.has_pending_images());
}

// Exercises a display: the image shows at the cursor once decoded, at its
// size in pixels, and the cursor moves right by its columns and down to
// its last row, unless C=1.
// Simulates a program that prints an image inline, as kitty's icat does,
// and shows it again elsewhere by its id.
#[test]
fn a_display_shows_the_image_at_the_cursor() {
    let mut term = placed(10, 5);
    // Print two letters, then an image of 25 by 30 pixels: 3 columns and
    // 2 rows of cells of 10 by 20.
    term.advance(b"ab");
    term.advance(rgb("a=T,i=1", 25, 30).as_bytes());
    assert_eq!(cursor(&mut term), (1, 5));
    // It shows once it decodes, and only then replies.
    assert!(cells(&mut term).is_empty());
    assert_eq!(decode(&mut term), 1);
    assert_eq!(replies(&mut term), "\x1b_Gi=1;OK\x1b\\");
    assert_eq!(cells(&mut term), [rect(2.0, 0.0, 2.5, 1.5)]);
    assert_eq!(sources(&mut term), [rect(0.0, 0.0, 25.0, 30.0)]);
    // Show it again with C=1: the reply comes at once and the cursor stays.
    term.advance(b"\x1b_Ga=p,i=1,C=1\x1b\\");
    assert_eq!(replies(&mut term), "\x1b_Gi=1;OK\x1b\\");
    assert_eq!(cursor(&mut term), (1, 5));
    assert_eq!(cells(&mut term)[1], rect(5.0, 1.0, 2.5, 1.5));
}

// Exercises the cursor after a display at the edges: an image that reaches
// the right edge leaves the cursor at the start of the next row, and one
// that passes the bottom scrolls the screen until it fits.
// Simulates an image printed at the end of a line and at the bottom of a
// full screen.
#[test]
fn a_display_moves_the_cursor_past_the_edges() {
    let mut term = placed(10, 5);
    term.advance(rgb("a=t,i=1", 25, 60).as_bytes());
    // From column 8, three columns reach the right edge: the cursor goes
    // down past the 3 rows and back to the first column.
    term.advance(b"\x1b[1;9H\x1b_Ga=p,i=1\x1b\\");
    assert_eq!(cursor(&mut term), (3, 0));
    // From the last row, the screen scrolls by two rows for the image.
    term.advance(b"\x1b[5;1H\x1b_Ga=p,i=1\x1b\\");
    assert_eq!(cursor(&mut term), (4, 3));
    decode(&mut term);
    let rows: Vec<f32> = cells(&mut term).iter().map(|cells| cells.y).collect();
    assert_eq!(rows, [-2.0, 2.0]);
}

// Exercises the keys that size a placement: c and r scale the image, one
// alone keeps its aspect, both box it centered, x, y, w and h show a part
// of it, and X and Y move it within its first cell.
// Simulates programs that fit images to the space of their layout.
#[test]
fn the_keys_of_a_display_size_the_placement() {
    let mut term = placed(20, 10);
    // Send an image of 40 by 20 pixels, and decode it.
    term.advance(rgb("a=t,i=1", 40, 20).as_bytes());
    decode(&mut term);
    replies(&mut term);
    // Show it at the same cell with each set of keys.
    for keys in ["c=2", "r=2", "c=4,r=4", "x=10,y=5,w=20,h=100", "X=3,Y=50"] {
        term.advance(format!("\x1b_Ga=p,i=1,C=1,{keys}\x1b\\").as_bytes());
    }
    let expected = [
        rect(0.0, 0.0, 2.0, 0.5),
        rect(0.0, 0.0, 8.0, 2.0),
        rect(0.0, 1.5, 4.0, 1.0),
        rect(0.0, 0.0, 2.0, 0.75),
        rect(0.3, 0.95, 4.0, 1.0),
    ];
    assert_eq!(cells(&mut term), expected);
    assert_eq!(sources(&mut term)[3], rect(10.0, 5.0, 20.0, 15.0));
    // A part outside the image shows nothing, and says so.
    term.advance(b"\x1b_Ga=p,i=1,x=40\x1b\\");
    assert_eq!(
        replies(&mut term),
        "\x1b_Gi=1;OK\x1b\\".repeat(5)
            + "\x1b_Gi=1;EINVAL:the part of the image to show is empty\x1b\\"
    );
}

// Exercises the ids of a display: a placement id replaces the placement
// with the same id, an image number shows the newest image with it, a
// missing image gets ENOENT, and without the size of a cell rappel cannot
// place anything.
// Simulates a program that moves a placement, one that names images by
// number, and a terminal whose binary has not given the size of a cell.
#[test]
fn a_display_finds_its_image_and_placement() {
    let mut term = placed(10, 5);
    term.advance(rgb("a=t,i=1", 10, 20).as_bytes());
    term.advance(rgb("a=t,I=7", 10, 20).as_bytes());
    term.advance(rgb("a=t,I=7", 10, 20).as_bytes());
    decode(&mut term);
    replies(&mut term);
    // The same placement id twice keeps the second placement.
    term.advance(b"\x1b_Ga=p,i=1,p=3,C=1\x1b\\\x1b[3;4H\x1b_Ga=p,i=1,p=3,C=1\x1b\\");
    assert_eq!(cells(&mut term), [rect(3.0, 2.0, 1.0, 1.0)]);
    assert_eq!(replies(&mut term), "\x1b_Gi=1,p=3;OK\x1b\\".repeat(2));
    // A number shows the newest image with it, and the reply names its id.
    term.advance(b"\x1b_Ga=p,I=7,C=1\x1b\\");
    assert_eq!(replies(&mut term), "\x1b_Gi=3,I=7;OK\x1b\\");
    // A missing image is not found.
    term.advance(b"\x1b_Ga=p,i=9\x1b\\");
    assert_eq!(
        replies(&mut term),
        "\x1b_Gi=9;ENOENT:no image has this id or number\x1b\\"
    );
    // Without the size of a cell, a display fails and keeps nothing.
    let mut term = Terminal::new(10, 5);
    term.advance(rgb("a=T,i=1", 10, 20).as_bytes());
    assert_eq!(
        replies(&mut term),
        "\x1b_Gi=1;EINVAL:the size of a cell is unknown\x1b\\"
    );
    assert!(!term.has_pending_images());
}

// Exercises the order of the snapshot: placements come by z-index, then by
// the id of their image, so that the later ones draw over the earlier.
// Simulates a program that stacks images at one cell.
#[test]
fn the_snapshot_orders_placements_by_z_index() {
    let mut term = placed(10, 5);
    term.advance(rgb("a=t,i=2", 10, 20).as_bytes());
    term.advance(rgb("a=t,i=1", 10, 20).as_bytes());
    decode(&mut term);
    // Place them in a mixed order.
    for keys in ["i=2,z=5", "i=1,z=5", "i=1,z=-1073741825", "i=2,z=-1"] {
        term.advance(format!("\x1b_Ga=p,C=1,{keys}\x1b\\").as_bytes());
    }
    let order: Vec<(i32, u64)> = snapshot(&mut term)
        .images()
        .iter()
        .map(|image| (image.z, image.pixels.id()))
        .collect();
    let ids: Vec<i32> = order.iter().map(|&(z, _)| z).collect();
    assert_eq!(ids, [-1073741825, -1, 5, 5]);
    assert!(order[2].1 > order[3].1);
}

// Exercises scrolling: a placement moves with its rows into the scrollback,
// shows there when the view scrolls back, and goes once its last row leaves
// the scrollback, while the image stays for other placements.
// Simulates an image printed by a command whose output then scrolls away.
#[test]
fn a_placement_scrolls_into_the_scrollback() {
    let mut term = placed(10, 3);
    // Show a 2-row image at the top, then scroll the screen by 3 rows.
    term.advance(rgb("a=T,i=1,C=1", 10, 40).as_bytes());
    decode(&mut term);
    term.advance(b"\x1b[3;1H\n\n\n");
    assert!(cells(&mut term).is_empty());
    // Scrolled back, it shows again above the screen.
    term.scroll_view_up(3);
    assert_eq!(cells(&mut term), [rect(0.0, 0.0, 1.0, 2.0)]);
    // Once its rows leave the scrollback, the placement goes.
    term.set_scrollback_limit(0);
    term.scroll_view_to_bottom();
    term.scroll_view_up(3);
    assert!(cells(&mut term).is_empty());
    replies(&mut term);
    term.advance(b"\x1b_Ga=p,i=1,C=1\x1b\\");
    assert_eq!(replies(&mut term), "\x1b_Gi=1;OK\x1b\\");
}

// Exercises scrolling within margins: only a placement entirely between
// them moves, cut at the margin it crosses, and a placement that leaves the
// region whole goes; others stay where they are.
// Simulates a program that scrolls a part of the screen with an image in
// it, and one above and across its margins.
#[test]
fn within_margins_only_the_placements_between_them_scroll() {
    let mut term = placed(10, 6);
    term.advance(rgb("a=t,i=1", 10, 20).as_bytes());
    term.advance(rgb("a=t,i=2", 10, 40).as_bytes());
    decode(&mut term);
    // Set margins on rows 2 to 5, then place one row of image 1 inside,
    // two rows of image 2 across the bottom margin and one row above.
    term.advance(b"\x1b[2;5r");
    term.advance(b"\x1b[3;1H\x1b_Ga=p,i=1,C=1\x1b\\");
    term.advance(b"\x1b[5;2H\x1b_Ga=p,i=2,C=1\x1b\\");
    term.advance(b"\x1b[1;3H\x1b_Ga=p,i=1,C=1\x1b\\");
    // Scroll the region up by one: only the inside one moves.
    term.advance(b"\x1b[S");
    let rows: Vec<(f32, f32)> = cells(&mut term).iter().map(|c| (c.x, c.y)).collect();
    assert_eq!(rows, [(0.0, 1.0), (2.0, 0.0), (1.0, 4.0)]);
    // Scroll it up again: the inside one leaves the region and goes.
    term.advance(b"\x1b[S");
    let rows: Vec<(f32, f32)> = cells(&mut term).iter().map(|c| (c.x, c.y)).collect();
    assert_eq!(rows, [(2.0, 0.0), (1.0, 4.0)]);
}

// Exercises the cut at a margin: a placement that a scroll moves across a
// margin keeps only its rows between the margins, and the part of the
// image that they show.
// Simulates a pager that scrolls an image out of its region row by row.
#[test]
fn a_scroll_cuts_a_placement_at_the_margin() {
    let mut term = placed(10, 6);
    term.advance(rgb("a=t,i=1", 10, 40).as_bytes());
    decode(&mut term);
    // Place two rows on rows 2 and 3, within margins on rows 2 to 5.
    term.advance(b"\x1b[2;5r\x1b[2;1H\x1b_Ga=p,i=1,C=1\x1b\\");
    // Scrolling up cuts the top row away.
    term.advance(b"\x1b[S");
    assert_eq!(cells(&mut term), [rect(0.0, 1.0, 1.0, 1.0)]);
    assert_eq!(sources(&mut term), [rect(0.0, 20.0, 10.0, 20.0)]);
    // Place it again on rows 4 and 5: scrolling down cuts the bottom row.
    term.advance(b"\x1b[4;1H\x1b_Ga=p,i=1,C=1\x1b\\\x1b[T");
    assert_eq!(cells(&mut term)[1], rect(0.0, 4.0, 1.0, 1.0));
    assert_eq!(sources(&mut term)[1], rect(0.0, 0.0, 10.0, 20.0));
    // On the alternate screen, scrolling the whole screen cuts at its top.
    term.advance(b"\x1b[r\x1b[?1049h\x1b_Ga=t,i=1,f=24,s=1,v=2;AAAAAAAA\x1b\\");
    decode(&mut term);
    term.advance(b"\x1b_Ga=p,i=1,C=1,r=2\x1b\\\x1b[S");
    assert_eq!(cells(&mut term), [rect(0.0, 0.0, 2.0, 1.0)]);
    assert_eq!(sources(&mut term), [rect(0.0, 1.0, 1.0, 1.0)]);
}

// Exercises a scroll of the primary screen within a bottom margin: the
// rows above the margin go to the scrollback with their placements, while a
// placement below the margin stays on its row.
// Simulates a program that keeps a status line with an image below its
// scrolling region.
#[test]
fn a_placement_below_the_bottom_margin_stays() {
    let mut term = placed(10, 5);
    term.advance(rgb("a=t,i=1", 10, 20).as_bytes());
    decode(&mut term);
    // Set margins on rows 1 to 3, then place the image on row 2, and on
    // row 5 below the margin.
    term.advance(b"\x1b[1;3r\x1b[2;1H\x1b_Ga=p,i=1,C=1\x1b\\");
    term.advance(b"\x1b[5;2H\x1b_Ga=p,i=1,C=1\x1b\\");
    // Scroll the region up by one: the first moves up, the second stays.
    term.advance(b"\x1b[S");
    let rows: Vec<(f32, f32)> = cells(&mut term).iter().map(|c| (c.x, c.y)).collect();
    assert_eq!(rows, [(0.0, 0.0), (1.0, 4.0)]);
    // Scroll again: the first goes into the scrollback, the second stays.
    term.advance(b"\x1b[S");
    assert_eq!(cells(&mut term), [rect(1.0, 4.0, 1.0, 1.0)]);
    // Scrolled back by a row, the first shows at the top of the view, and
    // the second keeps the last row of the screen, now below the view.
    term.scroll_view_up(1);
    let rows: Vec<(f32, f32)> = cells(&mut term).iter().map(|c| (c.x, c.y)).collect();
    assert_eq!(rows, [(0.0, 0.0), (1.0, 5.0)]);
}

// Exercises a resize of the alternate screen that drops the rows above the
// cursor: a placement moves up with its row, and one on a dropped row goes.
// Simulates a full-screen program with images whose window gets shorter.
#[test]
fn a_shorter_alternate_screen_moves_its_placements_up() {
    let mut term = placed(10, 4);
    // Enter the alternate screen, and keep an image there.
    term.advance(b"\x1b[?1049h");
    term.advance(rgb("a=t,i=1", 10, 20).as_bytes());
    decode(&mut term);
    // Place it on rows 1 and 3, then leave the cursor on row 4.
    term.advance(b"\x1b_Ga=p,i=1,C=1\x1b\\\x1b[3;1H\x1b_Ga=p,i=1,C=1\x1b\\\x1b[4;1H");
    // Two rows shorter, the screen drops its top two rows.
    term.resize(10, 2);
    assert_eq!(cells(&mut term), [rect(0.0, 0.0, 1.0, 1.0)]);
}

// Exercises the delete action by each key, in its lowercase form, which
// deletes placements and keeps the images.
// Simulates a program that clears its images by position, id, z-index,
// column and row.
#[test]
fn deletes_remove_the_placements_they_name() {
    let mut term = placed(10, 5);
    term.advance(rgb("a=t,i=1", 10, 20).as_bytes());
    term.advance(rgb("a=t,i=2", 10, 20).as_bytes());
    term.advance(rgb("a=t,I=4", 10, 20).as_bytes());
    decode(&mut term);
    replies(&mut term);
    let place = |term: &mut Terminal, keys: &str, row: u16, col: u16| {
        let at = format!("\x1b[{row};{col}H\x1b_Ga=p,C=1,{keys}\x1b\\");
        term.advance(at.as_bytes());
    };
    let shown = |term: &mut Terminal| -> Vec<(f32, f32)> {
        let mut at: Vec<_> = cells(term).iter().map(|c| (c.x, c.y)).collect();
        at.sort_by(|a, b| a.partial_cmp(b).unwrap());
        at
    };
    // Place images on the diagonal, and one more of image 1.
    place(&mut term, "i=1,p=1", 1, 1);
    place(&mut term, "i=1,p=2", 2, 2);
    place(&mut term, "i=2,z=-1", 3, 3);
    place(&mut term, "i=2,z=5", 4, 4);
    place(&mut term, "I=4", 5, 5);
    // Each delete takes the one it names, and leaves those on the diagonal
    // from a column on.
    let steps = [
        ("d=i,i=1,p=1", 1),
        ("d=p,x=2,y=2", 2),
        ("d=q,x=3,y=3,z=0", 2),
        ("d=q,x=3,y=3,z=-1", 3),
        ("d=z,z=5", 4),
        ("d=n,I=4", 5),
    ];
    for (keys, from) in steps {
        term.advance(format!("\x1b_Ga=d,{keys}\x1b\\").as_bytes());
        let left: Vec<(f32, f32)> = (from..5).map(|at| (at as f32, at as f32)).collect();
        assert_eq!(shown(&mut term), left, "{keys}");
    }
    // The column, the row, the cursor, a range of ids and the default.
    place(&mut term, "i=1", 1, 1);
    place(&mut term, "i=2", 2, 2);
    place(&mut term, "i=1", 3, 3);
    place(&mut term, "i=2", 4, 4);
    place(&mut term, "i=1", 5, 5);
    term.advance(b"\x1b_Ga=d,d=x,x=1\x1b\\\x1b_Ga=d,d=y,y=2\x1b\\");
    assert_eq!(shown(&mut term), [(2.0, 2.0), (3.0, 3.0), (4.0, 4.0)]);
    term.advance(b"\x1b[3;3H\x1b_Ga=d,d=c\x1b\\");
    assert_eq!(shown(&mut term), [(3.0, 3.0), (4.0, 4.0)]);
    term.advance(b"\x1b_Ga=d,d=r,x=2,y=2\x1b\\");
    assert_eq!(shown(&mut term), [(4.0, 4.0)]);
    term.advance(b"\x1b_Ga=d\x1b\\");
    assert!(shown(&mut term).is_empty());
    replies(&mut term);
    // Every image is still there, and deletes sent no reply.
    for id in 1..=3 {
        term.advance(format!("\x1b_Ga=p,i={id},C=1\x1b\\").as_bytes());
    }
    assert_eq!(
        replies(&mut term),
        "\x1b_Gi=1;OK\x1b\\\x1b_Gi=2;OK\x1b\\\x1b_Gi=3;OK\x1b\\"
    );
}

// Exercises the capital forms of delete: they free an image once no
// placement is left, but not one that another placement still shows, nor
// one that the delete did not touch.
// Simulates a program that frees the images it no longer needs.
#[test]
fn capital_deletes_free_the_images() {
    let mut term = placed(10, 5);
    for id in 1..=3 {
        term.advance(rgb(&format!("a=t,i={id}"), 10, 20).as_bytes());
    }
    term.advance(rgb("a=t,I=7", 10, 20).as_bytes());
    term.advance(rgb("a=t,I=7", 10, 20).as_bytes());
    decode(&mut term);
    // Show image 1 twice and image 2 once, and leave 3 unplaced.
    term.advance(b"\x1b_Ga=p,i=1,C=1\x1b\\\x1b[2;1H\x1b_Ga=p,i=1,C=1\x1b\\");
    term.advance(b"\x1b[3;1H\x1b_Ga=p,i=2,C=1\x1b\\");
    // Freeing at one cell keeps image 1, which shows elsewhere, and frees 2.
    term.advance(b"\x1b_Ga=d,d=P,x=1,y=1\x1b\\\x1b_Ga=d,d=P,x=1,y=3\x1b\\");
    // Freeing all visible ones frees 1 and leaves 3, which had none.
    term.advance(b"\x1b_Ga=d,d=A\x1b\\");
    // Freeing by number frees the newest image with it.
    term.advance(b"\x1b_Ga=d,d=N,I=7\x1b\\");
    replies(&mut term);
    for id in ["i=1", "i=2", "i=3", "I=7"] {
        term.advance(format!("\x1b_Ga=p,{id},C=1\x1b\\").as_bytes());
    }
    let missing = "ENOENT:no image has this id or number";
    assert_eq!(
        replies(&mut term),
        format!(
            "\x1b_Gi=1;{missing}\x1b\\\x1b_Gi=2;{missing}\x1b\\\x1b_Gi=3;OK\x1b\\\x1b_Gi=4,I=7;OK\x1b\\"
        )
    );
    // Freeing by id frees an image without a placement too.
    term.advance(b"\x1b_Ga=d,d=I,i=3\x1b\\\x1b_Ga=p,i=3\x1b\\");
    assert_eq!(replies(&mut term), format!("\x1b_Gi=3;{missing}\x1b\\"));
}

// Exercises the erases: ED 2 deletes the placements on the screen and the
// images left without one, ED 3 those in the scrollback, and the other
// erases leave images alone.
// Simulates the clear command, and a program that erases text around an
// image.
#[test]
fn erasing_the_screen_deletes_its_images() {
    let mut term = placed(10, 3);
    term.advance(rgb("a=t,i=1", 10, 20).as_bytes());
    term.advance(rgb("a=t,i=2", 10, 20).as_bytes());
    decode(&mut term);
    // One placement scrolls into the scrollback, one stays on the screen.
    term.advance(b"\x1b_Ga=p,i=2,C=1\x1b\\\x1b[3;1H\n\x1b_Ga=p,i=2,C=1\x1b\\");
    // Erasing text leaves them.
    term.advance(b"\x1b[J\x1b[1J\x1b[2K\x1b[X\x1b[P");
    term.scroll_view_up(1);
    assert_eq!(cells(&mut term).len(), 2);
    // ED 3 deletes the one in the scrollback.
    term.advance(b"\x1b[3J");
    assert_eq!(cells(&mut term), [rect(0.0, 2.0, 1.0, 1.0)]);
    // ED 2 deletes the other, and frees both images.
    replies(&mut term);
    term.advance(b"\x1b[2J\x1b_Ga=p,i=1\x1b\\\x1b_Ga=p,i=2\x1b\\");
    assert!(cells(&mut term).is_empty());
    let missing = "ENOENT:no image has this id or number";
    assert_eq!(
        replies(&mut term),
        format!("\x1b_Gi=1;{missing}\x1b\\\x1b_Gi=2;{missing}\x1b\\")
    );
}

// Exercises ED 3: it frees an image whose last placement it deletes, and
// keeps an image that still shows on the screen and one that was never
// placed.
// Simulates the clear command, whose ED 2 comes before its ED 3 and so
// leaves the images that show in the scrollback.
#[test]
fn erasing_the_scrollback_frees_the_images_it_leaves() {
    let mut term = placed(10, 3);
    term.advance(rgb("a=t,i=1", 10, 20).as_bytes());
    term.advance(rgb("a=t,i=2", 10, 20).as_bytes());
    term.advance(rgb("a=t,i=3", 10, 20).as_bytes());
    decode(&mut term);
    replies(&mut term);
    // Place images 1 and 3 on the top row, scroll it into the
    // scrollback, then place image 3 again on the screen.
    term.advance(b"\x1b_Ga=p,i=1,C=1\x1b\\\x1b[1;2H\x1b_Ga=p,i=3,C=1\x1b\\");
    term.advance(b"\x1b[3;1H\n\x1b[1;1H\x1b_Ga=p,i=3,C=1\x1b\\");
    replies(&mut term);
    // ED 3 deletes the placements in the scrollback.
    term.advance(b"\x1b[3J");
    assert_eq!(cells(&mut term), [rect(0.0, 0.0, 1.0, 1.0)]);
    // Image 1 is gone, images 2 and 3 are still there.
    term.advance(b"\x1b_Ga=p,i=1,C=1\x1b\\\x1b_Ga=p,i=2,C=1\x1b\\\x1b_Ga=p,i=3,C=1\x1b\\");
    let missing = "ENOENT:no image has this id or number";
    assert_eq!(
        replies(&mut term),
        format!("\x1b_Gi=1;{missing}\x1b\\\x1b_Gi=2;OK\x1b\\\x1b_Gi=3;OK\x1b\\")
    );
}

// Exercises ED 3 with a placement across the top of the screen: the
// placement stays, and its row on the screen still shows.
// Simulates clearing the scrollback while an image printed just before is
// partly scrolled out.
#[test]
fn erasing_the_scrollback_keeps_a_placement_on_the_screen() {
    let mut term = placed(10, 3);
    term.advance(rgb("a=t,i=1", 10, 40).as_bytes());
    decode(&mut term);
    // Place two rows at the top, then scroll one of them into the
    // scrollback.
    term.advance(b"\x1b_Ga=p,i=1,C=1\x1b\\\x1b[3;1H\n");
    let before = cells(&mut term);
    assert_eq!(before.len(), 1);
    // ED 3 keeps it as it was.
    term.advance(b"\x1b[3J");
    assert_eq!(cells(&mut term), before);
}

// Exercises a reflow: a placement moves with the cell it is anchored at,
// as the cursor does, when a narrower terminal wraps its line.
// Simulates a resize of the window with an image after some text.
#[test]
fn a_reflow_moves_a_placement_with_its_cell() {
    let mut term = placed(10, 3);
    term.advance(rgb("a=t,i=1", 10, 20).as_bytes());
    decode(&mut term);
    // Print 8 letters and place the image over the seventh.
    term.advance(b"abcdefgh\x1b[1;7H\x1b_Ga=p,i=1,C=1\x1b\\");
    // At 4 columns, the seventh letter is the third of the second row.
    term.resize(4, 3);
    assert_eq!(cells(&mut term), [rect(2.0, 1.0, 1.0, 1.0)]);
    // Back at 10 columns, it returns.
    term.resize(10, 3);
    assert_eq!(cells(&mut term), [rect(6.0, 0.0, 1.0, 1.0)]);
}
