use std::io::Write;

use flate2::{Compression, write::ZlibEncoder};
use rappel_vt::Terminal;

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
