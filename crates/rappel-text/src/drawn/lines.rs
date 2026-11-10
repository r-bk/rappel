use zeno::Command;

use super::canvas::Canvas;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Style {
    None,
    Light,
    Heavy,
    Double,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Lines {
    pub(super) up: Style,
    pub(super) right: Style,
    pub(super) down: Style,
    pub(super) left: Style,
}

#[derive(Clone, Copy)]
enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy)]
struct Thickness {
    light: u32,
    heavy: u32,
}

impl Thickness {
    fn of(canvas: &Canvas) -> Thickness {
        let light = light(canvas);
        Thickness {
            light,
            heavy: light + 2,
        }
    }
}

pub(super) fn light(canvas: &Canvas) -> u32 {
    (canvas.width / 5).max(1)
}

pub(super) fn draw(ch: char, canvas: &mut Canvas) {
    let thickness = Thickness::of(canvas);
    let (light, heavy) = (thickness.light, thickness.heavy);
    if let Some(lines) = lines(ch) {
        return lines_char(canvas, thickness, lines);
    }
    match ch {
        '\u{2504}' => dash_horizontal(canvas, thickness, 3, light, light.max(4)),
        '\u{2505}' => dash_horizontal(canvas, thickness, 3, heavy, light.max(4)),
        '\u{2506}' => dash_vertical(canvas, thickness, 3, light, light.max(4)),
        '\u{2507}' => dash_vertical(canvas, thickness, 3, heavy, light.max(4)),
        '\u{2508}' => dash_horizontal(canvas, thickness, 4, light, light.max(4)),
        '\u{2509}' => dash_horizontal(canvas, thickness, 4, heavy, light.max(4)),
        '\u{250a}' => dash_vertical(canvas, thickness, 4, light, light.max(4)),
        '\u{250b}' => dash_vertical(canvas, thickness, 4, heavy, light.max(4)),
        '\u{254c}' => dash_horizontal(canvas, thickness, 2, light, light),
        '\u{254d}' => dash_horizontal(canvas, thickness, 2, heavy, heavy),
        '\u{254e}' => dash_vertical(canvas, thickness, 2, light, heavy),
        '\u{254f}' => dash_vertical(canvas, thickness, 2, heavy, heavy),
        '\u{256d}' => arc(canvas, light, Corner::BottomRight),
        '\u{256e}' => arc(canvas, light, Corner::BottomLeft),
        '\u{256f}' => arc(canvas, light, Corner::TopLeft),
        '\u{2570}' => arc(canvas, light, Corner::TopRight),
        '\u{2571}' => diagonal_up(canvas, light),
        '\u{2572}' => diagonal_down(canvas, light),
        '\u{2573}' => {
            diagonal_up(canvas, light);
            diagonal_down(canvas, light);
        }
        '\u{23ba}' => scan_line(canvas, light, 1),
        '\u{23bb}' => scan_line(canvas, light, 3),
        '\u{23bc}' => scan_line(canvas, light, 7),
        '\u{23bd}' => scan_line(canvas, light, 9),
        _ => {}
    }
}

pub(super) fn lines(ch: char) -> Option<Lines> {
    use Style::{Double as D, Heavy as H, Light as L, None as N};
    let [up, right, down, left] = match ch {
        '\u{2500}' => [N, L, N, L],
        '\u{2501}' => [N, H, N, H],
        '\u{2502}' => [L, N, L, N],
        '\u{2503}' => [H, N, H, N],
        '\u{250c}' => [N, L, L, N],
        '\u{250d}' => [N, H, L, N],
        '\u{250e}' => [N, L, H, N],
        '\u{250f}' => [N, H, H, N],
        '\u{2510}' => [N, N, L, L],
        '\u{2511}' => [N, N, L, H],
        '\u{2512}' => [N, N, H, L],
        '\u{2513}' => [N, N, H, H],
        '\u{2514}' => [L, L, N, N],
        '\u{2515}' => [L, H, N, N],
        '\u{2516}' => [H, L, N, N],
        '\u{2517}' => [H, H, N, N],
        '\u{2518}' => [L, N, N, L],
        '\u{2519}' => [L, N, N, H],
        '\u{251a}' => [H, N, N, L],
        '\u{251b}' => [H, N, N, H],
        '\u{251c}' => [L, L, L, N],
        '\u{251d}' => [L, H, L, N],
        '\u{251e}' => [H, L, L, N],
        '\u{251f}' => [L, L, H, N],
        '\u{2520}' => [H, L, H, N],
        '\u{2521}' => [H, H, L, N],
        '\u{2522}' => [L, H, H, N],
        '\u{2523}' => [H, H, H, N],
        '\u{2524}' => [L, N, L, L],
        '\u{2525}' => [L, N, L, H],
        '\u{2526}' => [H, N, L, L],
        '\u{2527}' => [L, N, H, L],
        '\u{2528}' => [H, N, H, L],
        '\u{2529}' => [H, N, L, H],
        '\u{252a}' => [L, N, H, H],
        '\u{252b}' => [H, N, H, H],
        '\u{252c}' => [N, L, L, L],
        '\u{252d}' => [N, L, L, H],
        '\u{252e}' => [N, H, L, L],
        '\u{252f}' => [N, H, L, H],
        '\u{2530}' => [N, L, H, L],
        '\u{2531}' => [N, L, H, H],
        '\u{2532}' => [N, H, H, L],
        '\u{2533}' => [N, H, H, H],
        '\u{2534}' => [L, L, N, L],
        '\u{2535}' => [L, L, N, H],
        '\u{2536}' => [L, H, N, L],
        '\u{2537}' => [L, H, N, H],
        '\u{2538}' => [H, L, N, L],
        '\u{2539}' => [H, L, N, H],
        '\u{253a}' => [H, H, N, L],
        '\u{253b}' => [H, H, N, H],
        '\u{253c}' => [L, L, L, L],
        '\u{253d}' => [L, L, L, H],
        '\u{253e}' => [L, H, L, L],
        '\u{253f}' => [L, H, L, H],
        '\u{2540}' => [H, L, L, L],
        '\u{2541}' => [L, L, H, L],
        '\u{2542}' => [H, L, H, L],
        '\u{2543}' => [H, L, L, H],
        '\u{2544}' => [H, H, L, L],
        '\u{2545}' => [L, L, H, H],
        '\u{2546}' => [L, H, H, L],
        '\u{2547}' => [H, H, L, H],
        '\u{2548}' => [L, H, H, H],
        '\u{2549}' => [H, L, H, H],
        '\u{254a}' => [H, H, H, L],
        '\u{254b}' => [H, H, H, H],
        '\u{2550}' => [N, D, N, D],
        '\u{2551}' => [D, N, D, N],
        '\u{2552}' => [N, D, L, N],
        '\u{2553}' => [N, L, D, N],
        '\u{2554}' => [N, D, D, N],
        '\u{2555}' => [N, N, L, D],
        '\u{2556}' => [N, N, D, L],
        '\u{2557}' => [N, N, D, D],
        '\u{2558}' => [L, D, N, N],
        '\u{2559}' => [D, L, N, N],
        '\u{255a}' => [D, D, N, N],
        '\u{255b}' => [L, N, N, D],
        '\u{255c}' => [D, N, N, L],
        '\u{255d}' => [D, N, N, D],
        '\u{255e}' => [L, D, L, N],
        '\u{255f}' => [D, L, D, N],
        '\u{2560}' => [D, D, D, N],
        '\u{2561}' => [L, N, L, D],
        '\u{2562}' => [D, N, D, L],
        '\u{2563}' => [D, N, D, D],
        '\u{2564}' => [N, D, L, D],
        '\u{2565}' => [N, L, D, L],
        '\u{2566}' => [N, D, D, D],
        '\u{2567}' => [L, D, N, D],
        '\u{2568}' => [D, L, N, L],
        '\u{2569}' => [D, D, N, D],
        '\u{256a}' => [L, D, L, D],
        '\u{256b}' => [D, L, D, L],
        '\u{256c}' => [D, D, D, D],
        '\u{2574}' => [N, N, N, L],
        '\u{2575}' => [L, N, N, N],
        '\u{2576}' => [N, L, N, N],
        '\u{2577}' => [N, N, L, N],
        '\u{2578}' => [N, N, N, H],
        '\u{2579}' => [H, N, N, N],
        '\u{257a}' => [N, H, N, N],
        '\u{257b}' => [N, N, H, N],
        '\u{257c}' => [N, H, N, L],
        '\u{257d}' => [L, N, H, N],
        '\u{257e}' => [N, L, N, H],
        '\u{257f}' => [H, N, L, N],
        _ => return None,
    };
    Some(Lines {
        up,
        right,
        down,
        left,
    })
}

pub(super) fn draw_lines(canvas: &mut Canvas, lines: Lines) {
    lines_char(canvas, Thickness::of(canvas), lines);
}

fn lines_char(canvas: &mut Canvas, thickness: Thickness, lines: Lines) {
    use Style::{Double, Heavy, Light, None};
    let (width, height) = (canvas.width, canvas.height);
    let Thickness { light, heavy } = thickness;

    let h_light_top = height.saturating_sub(light) / 2;
    let h_light_bottom = h_light_top.saturating_add(light);
    let h_heavy_top = height.saturating_sub(heavy) / 2;
    let h_heavy_bottom = h_heavy_top.saturating_add(heavy);
    let h_double_top = h_light_top.saturating_sub(light);
    let h_double_bottom = h_light_bottom.saturating_add(light);

    let v_light_left = width.saturating_sub(light) / 2;
    let v_light_right = v_light_left.saturating_add(light);
    let v_heavy_left = width.saturating_sub(heavy) / 2;
    let v_heavy_right = v_heavy_left.saturating_add(heavy);
    let v_double_left = v_light_left.saturating_sub(light);
    let v_double_right = v_light_right.saturating_add(light);

    let up_bottom = if lines.left == Heavy || lines.right == Heavy {
        h_heavy_bottom
    } else if lines.left != lines.right || lines.down == lines.up {
        if lines.left == Double || lines.right == Double {
            h_double_bottom
        } else {
            h_light_bottom
        }
    } else if lines.left == None && lines.right == None {
        h_light_bottom
    } else {
        h_light_top
    };

    let down_top = if lines.left == Heavy || lines.right == Heavy {
        h_heavy_top
    } else if lines.left != lines.right || lines.up == lines.down {
        if lines.left == Double || lines.right == Double {
            h_double_top
        } else {
            h_light_top
        }
    } else if lines.left == None && lines.right == None {
        h_light_top
    } else {
        h_light_bottom
    };

    let left_right = if lines.up == Heavy || lines.down == Heavy {
        v_heavy_right
    } else if lines.up != lines.down || lines.left == lines.right {
        if lines.up == Double || lines.down == Double {
            v_double_right
        } else {
            v_light_right
        }
    } else if lines.up == None && lines.down == None {
        v_light_right
    } else {
        v_light_left
    };

    let right_left = if lines.up == Heavy || lines.down == Heavy {
        v_heavy_left
    } else if lines.up != lines.down || lines.right == lines.left {
        if lines.up == Double || lines.down == Double {
            v_double_left
        } else {
            v_light_left
        }
    } else if lines.up == None && lines.down == None {
        v_light_left
    } else {
        v_light_right
    };

    let mut fill = |x0: u32, y0: u32, x1: u32, y1: u32| {
        canvas.rect(x0 as i32, y0 as i32, x1 as i32, y1 as i32, 255);
    };

    match lines.up {
        None => {}
        Light => fill(v_light_left, 0, v_light_right, up_bottom),
        Heavy => fill(v_heavy_left, 0, v_heavy_right, up_bottom),
        Double => {
            let left_bottom = if lines.left == Double {
                h_light_top
            } else {
                up_bottom
            };
            let right_bottom = if lines.right == Double {
                h_light_top
            } else {
                up_bottom
            };
            fill(v_double_left, 0, v_light_left, left_bottom);
            fill(v_light_right, 0, v_double_right, right_bottom);
        }
    }

    match lines.right {
        None => {}
        Light => fill(right_left, h_light_top, width, h_light_bottom),
        Heavy => fill(right_left, h_heavy_top, width, h_heavy_bottom),
        Double => {
            let top_left = if lines.up == Double {
                v_light_right
            } else {
                right_left
            };
            let bottom_left = if lines.down == Double {
                v_light_right
            } else {
                right_left
            };
            fill(top_left, h_double_top, width, h_light_top);
            fill(bottom_left, h_light_bottom, width, h_double_bottom);
        }
    }

    match lines.down {
        None => {}
        Light => fill(v_light_left, down_top, v_light_right, height),
        Heavy => fill(v_heavy_left, down_top, v_heavy_right, height),
        Double => {
            let left_top = if lines.left == Double {
                h_light_bottom
            } else {
                down_top
            };
            let right_top = if lines.right == Double {
                h_light_bottom
            } else {
                down_top
            };
            fill(v_double_left, left_top, v_light_left, height);
            fill(v_light_right, right_top, v_double_right, height);
        }
    }

    match lines.left {
        None => {}
        Light => fill(0, h_light_top, left_right, h_light_bottom),
        Heavy => fill(0, h_heavy_top, left_right, h_heavy_bottom),
        Double => {
            let top_right = if lines.up == Double {
                v_light_left
            } else {
                left_right
            };
            let bottom_right = if lines.down == Double {
                v_light_left
            } else {
                left_right
            };
            fill(0, h_double_top, top_right, h_light_top);
            fill(0, h_light_bottom, bottom_right, h_double_bottom);
        }
    }
}

fn hline(canvas: &mut Canvas, x0: i32, x1: i32, y: i32, thickness: u32) {
    canvas.rect(x0, y, x1, y + thickness as i32, 255);
}

fn vline(canvas: &mut Canvas, y0: i32, y1: i32, x: i32, thickness: u32) {
    canvas.rect(x, y0, x + thickness as i32, y1, 255);
}

fn dash_horizontal(canvas: &mut Canvas, thickness: Thickness, count: u32, line: u32, gap: u32) {
    let (width, height) = (canvas.width, canvas.height);
    if width < 2 * count {
        let y = height.saturating_sub(thickness.light) / 2;
        return hline(canvas, 0, width as i32, y as i32, thickness.light);
    }
    let gap = gap.min(width / (2 * count));
    let dashes = width - count * gap;
    let (dash, mut extra) = (dashes / count, dashes % count);
    let y = (height.saturating_sub(line) / 2) as i32;
    let mut x = (gap / 2) as i32;
    for _ in 0..count {
        let mut x1 = x + dash as i32;
        if extra > 0 {
            extra -= 1;
            x1 += 1;
        }
        hline(canvas, x, x1, y, line);
        x = x1 + gap as i32;
    }
}

fn dash_vertical(canvas: &mut Canvas, thickness: Thickness, count: u32, line: u32, gap: u32) {
    let (width, height) = (canvas.width, canvas.height);
    if height < 2 * count {
        let x = width.saturating_sub(thickness.light) / 2;
        return vline(canvas, 0, height as i32, x as i32, thickness.light);
    }
    let gap = gap.min(height / (2 * count));
    let dashes = height - count * gap;
    let (dash, mut extra) = (dashes / count, dashes % count);
    let x = (width.saturating_sub(line) / 2) as i32;
    let mut y = 0;
    for _ in 0..count {
        let mut y1 = y + dash as i32;
        if extra > 0 {
            extra -= 1;
            y1 += 1;
        }
        vline(canvas, y, y1, x, line);
        y = y1 + gap as i32;
    }
}

fn arc(canvas: &mut Canvas, thickness: u32, corner: Corner) {
    let (width, height) = (canvas.width as f32, canvas.height as f32);
    let line = thickness as f32;
    let cx = (canvas.width.saturating_sub(thickness) / 2) as f32 + line / 2.0;
    let cy = (canvas.height.saturating_sub(thickness) / 2) as f32 + line / 2.0;
    let r = width.min(height) / 2.0;
    let s = 0.25;
    let (start, inner, x_sign, y_sign, end) = match corner {
        Corner::TopLeft => (0.0, cy - r, -1.0, -1.0, 0.0),
        Corner::TopRight => (0.0, cy - r, 1.0, -1.0, width),
        Corner::BottomLeft => (height, cy + r, -1.0, 1.0, 0.0),
        Corner::BottomRight => (height, cy + r, 1.0, 1.0, width),
    };
    let path = [
        Command::MoveTo([cx, start].into()),
        Command::LineTo([cx, inner].into()),
        Command::CurveTo(
            [cx, cy + y_sign * s * r].into(),
            [cx + x_sign * s * r, cy].into(),
            [cx + x_sign * r, cy].into(),
        ),
        Command::LineTo([end, cy].into()),
    ];
    canvas.stroke(&path, line);
}

fn diagonal(canvas: &mut Canvas, thickness: u32, rising: bool) {
    let (width, height) = (canvas.width as f32, canvas.height as f32);
    let slope_x = (width / height).min(1.0);
    let slope_y = (height / width).min(1.0);
    let (x0, x1) = (-0.5 * slope_x, width + 0.5 * slope_x);
    let (y0, y1) = if rising {
        (height + 0.5 * slope_y, -0.5 * slope_y)
    } else {
        (-0.5 * slope_y, height + 0.5 * slope_y)
    };
    let path = [
        Command::MoveTo([x0, y0].into()),
        Command::LineTo([x1, y1].into()),
    ];
    canvas.stroke(&path, thickness as f32);
}

pub(super) fn diagonal_up(canvas: &mut Canvas, thickness: u32) {
    diagonal(canvas, thickness, true);
}

pub(super) fn diagonal_down(canvas: &mut Canvas, thickness: u32) {
    diagonal(canvas, thickness, false);
}

fn scan_line(canvas: &mut Canvas, thickness: u32, scan: u32) {
    let lowest = canvas.height.saturating_sub(thickness);
    let middle = lowest / 2;
    let top = match scan {
        1 => 0,
        3 => middle.div_ceil(2),
        7 => middle + (lowest - middle).div_ceil(2),
        _ => lowest,
    };
    hline(canvas, 0, canvas.width as i32, top as i32, thickness);
}
