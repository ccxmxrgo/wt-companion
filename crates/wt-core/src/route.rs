//! The quickest way for a tank to a place on the map.
//!
//! The game says nothing about the ground, so it is read from the map's picture:
//! buildings and rocks are much darker than the ground round them, and water is
//! blue. Checked against 46,000 recorded positions of moving tanks (2026-12, 55 ground
//! maps): 1 in 800 was on something this calls closed, which is 1 in 14 of the ground.
//! On 339 stretches they drove (up to 90 s), the way found here was as long as theirs or
//! a little shorter, and the time was right on average, a quarter off either way. They
//! were no faster on roads than off them, so going round things decides the way, and a
//! road only breaks a tie. Slopes are not in the picture: it is a good suggestion, not a
//! promise.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use anyhow::{bail, Context, Result};
use zune_jpeg::{
    zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
    JpegDecoder,
};

use crate::maps::MapFrame;

/// Side of a cell of the terrain.
const CELL_M: f64 = 4.0;
/// Spawns can be outside the battle grid; past this the game turns you back.
const MARGIN_M: f64 = 300.0;
/// Bigger maps are the ones planes use.
const MAX_SPAN_M: f64 = 9000.0;
/// How much slower a wall or water is than open ground. Not endless: a picture read
/// wrong must not make a place unreachable.
const WALL: f32 = 40.0;
/// The same for a place with a dark line all round it: a pale roof, or a yard with
/// its gate closed. Less, because it is a guess.
const OUTLINED: f32 = 12.0;
/// How big such a place can be, in square metres.
const OUTLINED_M2: std::ops::RangeInclusive<f64> = 150.0..=25_000.0;
/// How much less blue than the usual ground a building on snow is.
const BROWN: f32 = 22.0;
/// Closer than this you are there.
pub const THERE_M: f64 = 30.0;

/// How fast you get along, for the time a way takes: the middle one of the recorded
/// tanks at first, then more and more your own while you move.
#[derive(Debug, Clone, PartialEq)]
pub struct Pace {
    metres: f64,
    seconds: f64,
}

impl Default for Pace {
    fn default() -> Self {
        Self { metres: 34.0 / 3.6 * 20.0, seconds: 20.0 }
    }
}

impl Pace {
    pub fn add(&mut self, kmh: f64, seconds: f64) {
        if kmh > 8.0 && seconds > 0.0 {
            self.metres += kmh / 3.6 * seconds;
            self.seconds += seconds;
        }
    }

    pub fn seconds_for(&self, metres: f64) -> f64 {
        metres * self.seconds / self.metres
    }
}

/// The ground of one battle, as far as its picture tells.
pub struct Terrain {
    w: usize,
    h: usize,
    /// The map image (0..1) at the corner of the first cell, and the size of a cell in it.
    origin: [f64; 2],
    step: [f64; 2],
    /// How much slower each cell is than open ground.
    slow: Vec<f32>,
}

/// The way to one place, from anywhere.
pub struct Field {
    to: [f64; 2],
    /// Cost from each cell to the place.
    left: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Way {
    /// On the map image (0..1), from you to the place.
    pub points: Vec<[f64; 2]>,
    pub metres: f64,
    /// It goes over something that looks like water, a building or rocks.
    pub crosses: bool,
}

/// Steps to the cells round one, and the cells a long step passes.
const MOVES: [(i32, i32); 16] = [
    (1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1),
    (2, 1), (2, -1), (-2, 1), (-2, -1), (1, 2), (1, -2), (-1, 2), (-1, -2),
];

impl Terrain {
    pub fn read(picture: &[u8], frame: &MapFrame) -> Result<Self> {
        let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
        let mut jpeg = JpegDecoder::new_with_options(ZCursor::new(picture), options);
        let rgb = jpeg.decode().ok().context("the map has no picture yet")?;
        let (w, h) = jpeg.dimensions().context("the map has no picture yet")?;
        Self::from_rgb(&rgb, w, h, frame)
    }

    fn from_rgb(rgb: &[u8], iw: usize, ih: usize, f: &MapFrame) -> Result<Self> {
        let span = [f.map_max[0] - f.map_min[0], f.map_max[1] - f.map_min[1]];
        if span.iter().any(|s| !(100.0..=MAX_SPAN_M).contains(s)) || rgb.len() < iw * ih * 3 {
            bail!("no ground map");
        }
        // The battle area and some room round it.
        let zero = f.grid_zero.unwrap_or([f.map_min[0], f.map_max[1]]);
        let size = f.grid_size.unwrap_or(span);
        let (west, north) = (zero[0] - f.map_min[0], f.map_max[1] - zero[1]);
        let from = [(west - MARGIN_M).max(0.0), (north - MARGIN_M).max(0.0)];
        let to = [(west + size[0] + MARGIN_M).min(span[0]), (north + size[1] + MARGIN_M).min(span[1])];
        let (w, h) = (((to[0] - from[0]) / CELL_M) as usize, ((to[1] - from[1]) / CELL_M) as usize);
        if w < 8 || h < 8 {
            bail!("no ground map");
        }
        let origin = [from[0] / span[0], from[1] / span[1]];
        let step = [CELL_M / span[0], CELL_M / span[1]];

        // Brightness and blue at half a cell.
        let (fw, fh) = (w * 2, h * 2);
        let (mut light, mut blue) = (vec![0f32; fw * fh], vec![0f32; fw * fh]);
        let edge = |i: usize, o: f64, s: f64, n: usize| (((o + i as f64 * s / 2.0) * n as f64) as usize).min(n - 1);
        for y in 0..fh {
            let (y0, y1) = (edge(y, origin[1], step[1], ih), edge(y + 1, origin[1], step[1], ih));
            for x in 0..fw {
                let (x0, x1) = (edge(x, origin[0], step[0], iw), edge(x + 1, origin[0], step[0], iw));
                let (mut l, mut b, mut n) = (0f32, 0f32, 0f32);
                for yy in y0..y1.max(y0 + 1) {
                    for xx in x0..x1.max(x0 + 1) {
                        let p = &rgb[(yy * iw + xx) * 3..][..3];
                        let (r, g, bl) = (p[0] as f32, p[1] as f32, p[2] as f32);
                        l += 0.3 * r + 0.59 * g + 0.11 * bl;
                        b += bl - r;
                        n += 1.0;
                    }
                }
                light[y * fw + x] = l / n;
                blue[y * fw + x] = b / n;
            }
        }
        let sharp = light;
        let (light, blue) = (blur(&sharp, fw, fh, 1), blur(&blue, fw, fh, 1));
        let ground = Ground::of(&light, fw, fh);
        let usual_blue = {
            let mut v: Vec<f32> = blue.iter().step_by(7).copied().collect();
            let mid = v.len() / 2;
            *v.select_nth_unstable_by(mid, f32::total_cmp).1
        };

        let mut slow = vec![0f32; w * h];
        let mut water = vec![false; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut sum = 0.0;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (fx, fy) = (x * 2 + dx, y * 2 + dy);
                    let i = fy * fw + fx;
                    let wet = blue[i] > 13.0 && blue[i] - usual_blue > 30.0;
                    water[y * w + x] |= wet;
                    sum += if wet { WALL } else { slowness(light[i] / ground.at(fx, fy)) };
                }
                slow[y * w + x] = sum / 4.0;
            }
        }
        let snow = dark_roads(&slow, &water, w, h);
        if let Some(wide) = &snow {
            // There, buildings are the brown places.
            for i in (0..w * h).filter(|&i| !water[i] && !wide[i]) {
                let f = i / w * 2 * fw + i % w * 2;
                let b = (blue[f] + blue[f + 1] + blue[f + fw] + blue[f + fw + 1]) / 4.0;
                slow[i] = if b - usual_blue < -BROWN { WALL } else { 1.0 };
            }
        }
        let ink = |x: usize, y: usize| {
            let l = sharp[y * fw + x] / ground.at(x, y);
            // Dark, or a thin line much darker than both its sides.
            l < 0.5 || l < 0.8 && x >= 2 && y >= 2 && x + 2 < fw && y + 2 < fh && {
                let at = |x: usize, y: usize| sharp[y * fw + x];
                let sides = [
                    at(x, y - 2).min(at(x, y + 2)),
                    at(x - 2, y).min(at(x + 2, y)),
                    at(x - 2, y - 2).min(at(x + 2, y + 2)),
                    at(x + 2, y - 2).min(at(x - 2, y + 2)),
                ];
                at(x, y) < 0.68 * sides.into_iter().fold(0.0, f32::max)
            }
        };
        let in_line = if snow.is_some() { vec![false; fw * fh] } else { outlined(fw, fh, (CELL_M / 2.0).powi(2), ink) };
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let n = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().filter(|(dx, dy)| in_line[(y * 2 + dy) * fw + x * 2 + dx]).count();
                if n >= 2 {
                    slow[i] = slow[i].max(OUTLINED);
                }
                // Outside the grid the game soon sends you back.
                let (mx, my) = (from[0] + (x as f64 + 0.5) * CELL_M, from[1] + (y as f64 + 0.5) * CELL_M);
                if !(west..=west + size[0]).contains(&mx) || !(north..=north + size[1]).contains(&my) {
                    slow[i] *= 1.5;
                }
            }
        }
        Ok(Self { w, h, origin, step, slow })
    }

    fn cell(&self, p: [f64; 2]) -> Option<usize> {
        let (x, y) = ((p[0] - self.origin[0]) / self.step[0], (p[1] - self.origin[1]) / self.step[1]);
        (x >= 0.0 && y >= 0.0 && x < self.w as f64 && y < self.h as f64).then(|| y as usize * self.w + x as usize)
    }

    fn centre(&self, i: usize) -> [f64; 2] {
        let (x, y) = ((i % self.w) as f64, (i / self.w) as f64);
        [self.origin[0] + (x + 0.5) * self.step[0], self.origin[1] + (y + 0.5) * self.step[1]]
    }

    fn metres(&self, a: [f64; 2], b: [f64; 2]) -> f64 {
        ((b[0] - a[0]) / self.step[0]).hypot((b[1] - a[1]) / self.step[1]) * CELL_M
    }

    /// The neighbour one move away and what the move costs.
    fn step_to(&self, i: usize, (dx, dy): (i32, i32)) -> Option<(usize, u32)> {
        let (x, y) = ((i % self.w) as i32, (i / self.w) as i32);
        let (nx, ny) = (x + dx, y + dy);
        if nx < 0 || ny < 0 || nx >= self.w as i32 || ny >= self.h as i32 {
            return None;
        }
        let at = |x: i32, y: i32| self.slow[y as usize * self.w + x as usize];
        let n = ny as usize * self.w + nx as usize;
        let ends = self.slow[i] + self.slow[n];
        let mean = if dx.abs() + dy.abs() == 3 {
            // A long step passes between two cells: both count.
            let (hx, hy) = (dx / 2, dy / 2);
            (ends + at(x + hx, y + hy) + at(nx - hx, ny - hy)) / 4.0
        } else {
            ends / 2.0
        };
        Some((n, (mean * (dx as f32).hypot(dy as f32) * 32.0) as u32 + 1))
    }

    /// The way to `to` from everywhere, or `None` when it is outside the battle area.
    pub fn field(&self, to: [f64; 2]) -> Option<Field> {
        let goal = self.cell(to)?;
        let mut left = vec![u32::MAX; self.w * self.h];
        left[goal] = 0;
        let mut open = BinaryHeap::from([Reverse((0u32, goal as u32))]);
        while let Some(Reverse((d, i))) = open.pop() {
            let i = i as usize;
            if d > left[i] {
                continue;
            }
            for m in MOVES {
                if let Some((n, c)) = self.step_to(i, m) {
                    if d + c < left[n] {
                        left[n] = d + c;
                        open.push(Reverse((d + c, n as u32)));
                    }
                }
            }
        }
        Some(Field { to, left })
    }

    /// What a straight line costs, and how many metres of it look closed.
    fn line(&self, a: [f64; 2], b: [f64; 2]) -> (f64, f64) {
        let len = self.metres(a, b);
        let n = (len / (CELL_M / 2.0)).ceil().max(1.0) as usize;
        let (mut cost, mut closed) = (0.0, 0.0);
        for k in 0..n {
            let t = (k as f64 + 0.5) / n as f64;
            let slow = self.cell([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]).map_or(WALL, |i| self.slow[i]);
            cost += slow as f64;
            closed += f64::from(slow >= WALL * 0.6);
        }
        (cost / n as f64 * len, closed / n as f64 * len)
    }

    /// The way from where you are, or `None` when you are outside the battle area.
    pub fn way(&self, field: &Field, from: [f64; 2]) -> Option<Way> {
        let mut i = self.cell(from)?;
        let mut all = vec![from];
        while field.left[i] > 0 {
            let (n, _) = MOVES
                .iter()
                .filter_map(|&m| self.step_to(i, m))
                .filter(|&(n, _)| field.left[n] < field.left[i])
                .min_by_key(|&(n, c)| field.left[n].saturating_add(c))?;
            i = n;
            all.push(self.centre(i));
        }
        // The exact place, not the middle of its cell.
        if all.len() > 1 {
            all.pop();
        }
        all.push(field.to);

        // Cells only go sixteen ways: straighten what costs the same straight.
        let mut points = vec![from];
        let mut at = 0;
        while at + 1 < all.len() {
            let (mut next, mut along) = (at + 1, self.line(all[at], all[at + 1]).0);
            for j in at + 2..all.len() {
                along += self.line(all[j - 1], all[j]).0;
                if self.line(all[at], all[j]).0 <= along * 1.01 + 1.0 {
                    next = j;
                } else if j > next + 12 {
                    break;
                }
            }
            points.push(all[next]);
            at = next;
        }
        let metres = points.windows(2).map(|p| self.metres(p[0], p[1])).sum();
        let closed: f64 = points.windows(2).map(|p| self.line(p[0], p[1]).1).sum();
        Some(Way { points, metres, crosses: closed > 12.0 })
    }

    pub fn straight(&self, a: [f64; 2], b: [f64; 2]) -> f64 {
        self.metres(a, b)
    }
}

/// How much slower a tank is on ground `light` times as bright as what is round it.
fn slowness(light: f32) -> f32 {
    let between = |a: f32, b: f32, from: f32, to: f32| from + (to - from) * (light - a) / (b - a);
    match light {
        l if l < 0.5 => WALL,
        l if l < 0.6 => between(0.5, 0.6, WALL, 3.0),
        l if l < 0.85 => between(0.6, 0.85, 3.0, 1.0),
        l if l < 1.25 => 1.0,
        // Most often a road or a street.
        _ => 0.85,
    }
}

/// Whether this map draws its roads as dark as others draw buildings, as one on snow
/// does. Roads are long and thin: some dark line there runs for 800 m and no part of it
/// is wider than 24 m. Then every dark place is a road, except the wide ones.
fn dark_roads(slow: &[f32], water: &[bool], w: usize, h: usize) -> Option<Vec<bool>> {
    const WIDE: usize = 7; // cells
    let dark: Vec<bool> = (0..w * h).map(|i| slow[i] >= WALL * 0.6 && !water[i]).collect();
    let mut wide = vec![false; w * h];
    for y in 0..h.saturating_sub(WIDE - 1) {
        for x in 0..w.saturating_sub(WIDE - 1) {
            if (y..y + WIDE).all(|yy| dark[yy * w + x..][..WIDE].iter().all(|d| *d)) {
                (y..y + WIDE).for_each(|yy| wide[yy * w + x..][..WIDE].fill(true));
            }
        }
    }
    let mut seen = vec![false; w * h];
    let mut part = vec![];
    let runs = (0..w * h).any(|start| {
        if seen[start] || !dark[start] {
            return false;
        }
        seen[start] = true;
        part.clear();
        part.push(start);
        let mut k = 0;
        let (mut x0, mut x1, mut y0, mut y1) = (w, 0, h, 0);
        while k < part.len() {
            let (x, y) = (part[k] % w, part[k] / w);
            k += 1;
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
            for yy in y.saturating_sub(1)..(y + 2).min(h) {
                for xx in x.saturating_sub(1)..(x + 2).min(w) {
                    let n = yy * w + xx;
                    if !seen[n] && dark[n] {
                        seen[n] = true;
                        part.push(n);
                    }
                }
            }
        }
        ((x1 - x0).max(y1 - y0) + 1) as f64 * CELL_M >= 800.0 && !part.iter().any(|&i| wide[i])
    });
    runs.then_some(wide)
}

/// The places with a line of `ink` all round them. Gaps in it of one pixel, too
/// narrow for a tank, count as closed.
fn outlined(w: usize, h: usize, pixel_m2: f64, ink: impl Fn(usize, usize) -> bool) -> Vec<bool> {
    let mut shut = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            if ink(x, y) {
                for (xx, yy) in [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)] {
                    if xx < w && yy < h {
                        shut[yy * w + xx] = true;
                    }
                }
            }
        }
    }
    let mut out = vec![false; w * h];
    let mut part = vec![];
    for start in 0..w * h {
        if shut[start] {
            continue;
        }
        shut[start] = true;
        part.clear();
        part.push(start);
        let mut k = 0;
        while k < part.len() {
            let i = part[k];
            k += 1;
            let (x, y) = (i % w, i / w);
            for (go, n) in [(x > 0, i.wrapping_sub(1)), (x + 1 < w, i + 1), (y > 0, i.wrapping_sub(w)), (y + 1 < h, i + w)] {
                if go && !shut[n] {
                    shut[n] = true;
                    part.push(n);
                }
            }
        }
        if OUTLINED_M2.contains(&(part.len() as f64 * pixel_m2)) {
            part.iter().for_each(|&i| out[i] = true);
        }
    }
    out
}

/// Mean of the square `r` cells round each one.
fn blur(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let pass = |v: &[f32], w: usize, h: usize| {
        // Along the rows, giving the result turned on its side.
        let mut out = vec![0f32; w * h];
        for y in 0..h {
            let row = &v[y * w..][..w];
            for x in 0..w {
                let near = &row[x.saturating_sub(r)..(x + r + 1).min(w)];
                out[x * h + y] = near.iter().sum::<f32>() / near.len() as f32;
            }
        }
        out
    };
    pass(&pass(v, w, h), h, w)
}

/// How bright the open ground round a place is: what 60 % of the 200 m round it stay under.
struct Ground {
    w: usize,
    h: usize,
    light: Vec<f32>,
}

impl Ground {
    /// Side of a block, in half cells.
    const B: usize = 8;

    fn of(light: &[f32], fw: usize, fh: usize) -> Self {
        let (w, h) = (fw.div_ceil(Self::B), fh.div_ceil(Self::B));
        let mut block = vec![0f32; w * h];
        for (i, b) in block.iter_mut().enumerate() {
            let (x, y) = (i % w * Self::B, i / w * Self::B);
            let (mut sum, mut n) = (0.0, 0.0);
            for yy in y..(y + Self::B).min(fh) {
                for v in &light[yy * fw + x..yy * fw + (x + Self::B).min(fw)] {
                    sum += v;
                    n += 1.0;
                }
            }
            *b = sum / n;
        }
        const R: usize = 6;
        let mut near = Vec::with_capacity((2 * R + 1).pow(2));
        let bright: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                near.clear();
                for yy in y.saturating_sub(R)..(y + R + 1).min(h) {
                    near.extend_from_slice(&block[yy * w + x.saturating_sub(R)..yy * w + (x + R + 1).min(w)]);
                }
                let k = near.len() * 6 / 10;
                *near.select_nth_unstable_by(k, f32::total_cmp).1
            })
            .collect();
        Self { w, h, light: blur(&blur(&bright, w, h, 2), w, h, 2) }
    }

    fn at(&self, fx: usize, fy: usize) -> f32 {
        let on = |v: usize, n: usize| {
            let p = ((v as f32 + 0.5) / Self::B as f32 - 0.5).clamp(0.0, (n - 1) as f32);
            (p as usize, (p as usize + 1).min(n - 1), p.fract())
        };
        let ((x0, x1, tx), (y0, y1, ty)) = (on(fx, self.w), on(fy, self.h));
        let v = |x: usize, y: usize| self.light[y * self.w + x];
        let (top, low) = (v(x0, y0) * (1.0 - tx) + v(x1, y0) * tx, v(x0, y1) * (1.0 - tx) + v(x1, y1) * tx);
        (top * (1.0 - ty) + low * ty).max(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: usize = 600;
    const GRASS: [u8; 3] = [90, 110, 60];

    /// A picture of 1200 m, 2 m a pixel, painted by `paint`.
    fn ground(paint: impl Fn(usize, usize) -> [u8; 3]) -> Terrain {
        let rgb: Vec<u8> = (0..N * N).flat_map(|i| paint(i % N, i / N)).collect();
        let frame = MapFrame { map_min: [0.0, 0.0], map_max: [1200.0, 1200.0], ..Default::default() };
        Terrain::from_rgb(&rgb, N, N, &frame).unwrap()
    }

    fn way(t: &Terrain, from: [f64; 2], to: [f64; 2]) -> Way {
        t.way(&t.field(to).unwrap(), from).unwrap()
    }

    /// Whether the way passes within `r` pixels of a place.
    fn passes(w: &Way, x: f64, y: f64, r: f64) -> bool {
        w.points.windows(2).any(|p| {
            (0..=200).any(|k| {
                let t = k as f64 / 200.0;
                let at = |i: usize| (p[0][i] + (p[1][i] - p[0][i]) * t) * N as f64;
                (at(0) - x).hypot(at(1) - y) <= r
            })
        })
    }

    #[test]
    fn open_ground_is_a_straight_line() {
        let t = ground(|_, _| GRASS);
        let w = way(&t, [0.2, 0.3], [0.8, 0.55]);
        assert_eq!(w.points, [[0.2, 0.3], [0.8, 0.55]]);
        assert!((w.metres - 780.0).abs() < 1.0, "{}", w.metres);
        assert!(!w.crosses);
        assert!(t.field([1.2, 0.5]).is_none());
        assert!(t.way(&t.field([0.5, 0.5]).unwrap(), [-0.1, 0.5]).is_none());
    }

    #[test]
    fn goes_round_buildings_and_over_the_bridge() {
        // A river down the middle with one bridge, and a dark block on the way to it.
        let t = ground(|x, y| match (x, y) {
            (290..310, 100..112) => [150, 150, 150],
            (290..310, _) => [50, 80, 120],
            (150..200, 90..300) => [30, 32, 30],
            _ => GRASS,
        });
        let w = way(&t, [0.1, 0.4], [0.9, 0.4]);
        assert!(passes(&w, 300.0, 106.0, 6.0), "{:?}", w.points);
        assert!(!w.crosses && w.metres > 1000.0);
        assert!(!passes(&w, 175.0, 200.0, 24.0));

        // With no bridge it says so instead of finding nothing.
        let t = ground(|x, _| if (290..310).contains(&x) { [50, 80, 120] } else { GRASS });
        assert!(way(&t, [0.1, 0.4], [0.9, 0.4]).crosses);
    }

    #[test]
    fn a_pale_roof_with_a_dark_outline_is_a_building() {
        let paint = |x: usize, y: usize, line: bool| {
            let (dx, dy) = (x.abs_diff(300), y.abs_diff(300));
            if line && dx.max(dy) == 40 { [20, 20, 20] } else if dx.max(dy) < 40 { [100, 104, 96] } else { GRASS }
        };
        let through = |line| passes(&way(&ground(|x, y| paint(x, y, line)), [0.2, 0.5], [0.8, 0.5]), 300.0, 300.0, 30.0);
        assert!(!through(true));
        assert!(through(false));
    }

    #[test]
    fn dark_roads_on_snow_are_roads_and_brown_is_a_building() {
        const SNOW: [u8; 3] = [170, 175, 185];
        let paint = |x: usize, y: usize| match (x, y) {
            (250..350, 270..330) => [140, 120, 95],
            (_, 100..106) | (100..106, _) => [60, 62, 66],
            _ => SNOW,
        };
        let t = ground(paint);
        let across = way(&t, [0.3, 0.05], [0.3, 0.4]);
        assert_eq!(across.points.len(), 2, "{across:?}");
        assert!(!across.crosses);
        assert!(!passes(&way(&t, [0.3, 0.5], [0.7, 0.5]), 300.0, 300.0, 25.0));
    }

    #[test]
    fn no_way_on_the_planes_map_or_without_a_picture() {
        let frame = MapFrame { map_min: [0.0, 0.0], map_max: [65536.0, 65536.0], ..Default::default() };
        assert!(Terrain::from_rgb(&[0; 12], 2, 2, &frame).is_err());
        assert!(Terrain::read(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>", &MapFrame::default()).is_err());
    }

    #[test]
    fn the_time_follows_your_own_pace() {
        let mut p = Pace::default();
        assert!((p.seconds_for(340.0) - 36.0).abs() < 0.1);
        p.add(3.0, 100.0); // aiming, not travelling
        assert_eq!(p, Pace::default());
        p.add(60.0, 300.0);
        assert!((p.seconds_for(1000.0) - 61.6).abs() < 0.5, "{}", p.seconds_for(1000.0));
    }
}
