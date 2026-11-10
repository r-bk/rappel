use std::f32::consts::SQRT_2;

use zeno::Command;

use super::{
    canvas::Canvas,
    lines::{diagonal_down, diagonal_up, light},
};

pub(super) const ARC: f32 = (SQRT_2 - 1.0) * 4.0 / 3.0;

pub(super) fn draw(ch: char, canvas: &mut Canvas) {
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let light = light(canvas);
    match ch {
        '\u{e0b0}' => triangle(canvas, [(0.0, 0.0), (w, h / 2.0), (0.0, h)]),
        '\u{e0b1}' => chevron(canvas, light),
        '\u{e0b2}' => triangle(canvas, [(w, 0.0), (0.0, h / 2.0), (w, h)]),
        '\u{e0b3}' => {
            chevron(canvas, light);
            canvas.flip_horizontal();
        }
        '\u{e0b4}' => half_circle(canvas),
        '\u{e0b5}' => half_circle_outline(canvas, light),
        '\u{e0b6}' => {
            half_circle(canvas);
            canvas.flip_horizontal();
        }
        '\u{e0b7}' => {
            half_circle_outline(canvas, light);
            canvas.flip_horizontal();
        }
        '\u{e0b8}' => triangle(canvas, [(0.0, 0.0), (w, h), (0.0, h)]),
        '\u{e0b9}' | '\u{e0bf}' => diagonal_down(canvas, light),
        '\u{e0ba}' => triangle(canvas, [(w, 0.0), (w, h), (0.0, h)]),
        '\u{e0bb}' | '\u{e0bd}' => diagonal_up(canvas, light),
        '\u{e0bc}' => triangle(canvas, [(0.0, 0.0), (w, 0.0), (0.0, h)]),
        '\u{e0be}' => triangle(canvas, [(0.0, 0.0), (w, 0.0), (w, h)]),
        '\u{e0d2}' => trapezoids(canvas, light),
        '\u{e0d4}' => {
            trapezoids(canvas, light);
            canvas.flip_horizontal();
        }
        _ => {}
    }
}

pub(super) fn polygon(points: &[(f32, f32)]) -> Vec<Command> {
    let mut path: Vec<Command> = points
        .iter()
        .enumerate()
        .map(|(i, &point)| match i {
            0 => Command::MoveTo(point.into()),
            _ => Command::LineTo(point.into()),
        })
        .collect();
    path.push(Command::Close);
    path
}

fn triangle(canvas: &mut Canvas, points: [(f32, f32); 3]) {
    canvas.fill(&polygon(&points));
}

fn chevron(canvas: &mut Canvas, thickness: u32) {
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let path = [
        Command::MoveTo([0.0, 0.0].into()),
        Command::LineTo([w, h / 2.0].into()),
        Command::LineTo([0.0, h].into()),
    ];
    canvas.stroke(&path, thickness as f32);
}

fn half_circle_path(canvas: &Canvas, inset: f32) -> [Command; 4] {
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let r = w.min(h / 2.0);
    let inner = r - inset;
    [
        Command::MoveTo([0.0, inset].into()),
        Command::CurveTo(
            [inner * ARC, inset].into(),
            [inner, r - inner * ARC].into(),
            [inner, r].into(),
        ),
        Command::LineTo([inner, h - r].into()),
        Command::CurveTo(
            [inner, h - r + inner * ARC].into(),
            [inner * ARC, h - inset].into(),
            [0.0, h - inset].into(),
        ),
    ]
}

fn half_circle(canvas: &mut Canvas) {
    let mut path = half_circle_path(canvas, 0.0).to_vec();
    path.push(Command::Close);
    canvas.fill(&path);
}

fn half_circle_outline(canvas: &mut Canvas, thickness: u32) {
    let path = half_circle_path(canvas, thickness as f32 / 2.0);
    canvas.stroke(&path, thickness as f32);
}

fn trapezoids(canvas: &mut Canvas, thickness: u32) {
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let gap = thickness as f32 / 2.0;
    canvas.fill(&polygon(&[
        (0.0, 0.0),
        (w, 0.0),
        (w / 2.0, h / 2.0 - gap),
        (0.0, h / 2.0 - gap),
    ]));
    canvas.fill(&polygon(&[
        (0.0, h),
        (w, h),
        (w / 2.0, h / 2.0 + gap),
        (0.0, h / 2.0 + gap),
    ]));
}
