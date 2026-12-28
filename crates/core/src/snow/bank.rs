//! Snow that lies somewhere. It has a width and a depth: cells in rows, from the back to the front, each as high as the snow is
//! there. What is taken out of it leaves a hole, what rolls over it a furrow, and steep walls slide until they hold.

use super::{Shelf, Weather};
use crate::geom::Rect;

/// Everything is seen a little from above: what a thing further away gains in height on the screen, and what is left of what
/// stands upright.
pub const TILT: f32 = 0.42;
pub const RISE: f32 = 0.9075;

/// Width of a cell. This and all that follows is for a scale of 1: see `Weather::unit`.
pub const COLUMN: f32 = 5.0;
/// Rows, and how far back they go, on a window and at the foot of a monitor.
const NARROW: (usize, f32) = (10, 34.0);
const WIDE: (usize, f32) = (24, 150.0);
/// How high it gets, once enough has fallen.
pub const DEEP: f32 = 92.0;
pub const TOP: f32 = 44.0;
/// Here and there it gets a little higher than that.
pub const CROWN: f32 = 1.12;
/// This much comes sooner than the rest.
const FIRST: f32 = 9.0;
/// It holds together: walls stand steeper than those of sand.
const STEEP: f32 = 1.25;

/// The same as a `Shelf` with snow on.
#[derive(Clone, Debug)]
pub struct Ledge {
    pub id: isize,
    pub x: f32,
    pub y: f32,
    pub ground: bool,
    /// How high it is in the middle of each cell: row after row, the one at the back first.
    pub cells: Vec<f32>,
    pub rows: usize,
    /// The mean of each column.
    pub depth: Vec<f32>,
    /// Changes with what can be seen of it.
    pub version: u32,
    pub(super) most: Vec<f32>,
    /// Nothing is behind it that somebody may want to click.
    pub(super) free: Vec<bool>,
    column: f32,
    /// How far back it can go. See `reach`.
    pub back: f32,
    /// Where the edge of the shelf is between its back, 0, and its front, 1. The foot of a monitor goes on towards the eye: what
    /// lies there is seen once the snow is high enough.
    pub edge: f32,
    pub(super) vx: f32,
    pub(super) vy: f32,
}

impl Ledge {
    pub(super) fn new(s: &Shelf, unit: f32) -> Self {
        let column = COLUMN * unit;
        let n = (s.w / column).ceil().max(1.0) as usize;
        let (rows, back) = if s.ground { WIDE } else { NARROW };
        Self {
            id: s.id,
            x: s.x,
            y: s.y,
            ground: s.ground,
            cells: vec![0.0; n * rows],
            rows,
            depth: vec![0.0; n],
            version: 0,
            most: Vec::new(),
            free: Vec::new(),
            column,
            back: back * unit,
            edge: if s.ground { 0.5 } else { 1.0 },
            vx: 0.0,
            vy: 0.0,
        }
    }

    pub fn columns(&self) -> usize {
        self.depth.len()
    }

    pub fn width(&self) -> f32 {
        self.depth.len() as f32 * self.column
    }

    /// Width of one column.
    pub fn step(&self) -> f32 {
        self.column
    }

    pub(super) fn at(&self, x: f32) -> Option<usize> {
        let i = (x - self.x) / self.column;
        (i >= 0.0 && i < self.depth.len() as f32).then_some(i as usize)
    }

    /// How far back the snow goes here. A dusting keeps to the edge: further back it would float in the air.
    pub fn reach(&self, c: usize) -> f32 {
        let full = if self.ground { 20.0 } else { 9.0 } * self.column / COLUMN;
        let k = (self.depth[c] / full).min(1.0);
        self.back * k * (2.0 - k)
    }

    /// Where a point of its surface is on the screen. `z`: 0 at the back, 1 at the front.
    pub(super) fn skin(&self, c: usize, z: f32) -> f32 {
        let row = ((z * self.rows as f32) as usize).min(self.rows - 1);
        self.y - self.cells[row * self.columns() + c] * RISE - (self.edge - z) * self.reach(c) * TILT
    }

    /// The highest point of the screen where there is some.
    pub(super) fn crest(&self, c: usize) -> f32 {
        let n = self.rows as f32;
        (0..self.rows).map(|r| self.skin(c, (r as f32 + 0.5) / n)).fold(self.y, f32::min)
    }

    /// What a thing in the middle stands on: it sinks in by `sunk` of the snow there.
    pub(super) fn bed(&self, c: usize, sunk: f32) -> f32 {
        let (from, to) = (self.rows * 2 / 5, self.rows * 3 / 5);
        let mean = (from..to).map(|r| self.cells[r * self.columns() + c]).sum::<f32>() / (to - from).max(1) as f32;
        self.y - mean * (1.0 - sunk) * RISE - (self.edge - 0.5) * self.reach(c) * TILT
    }

    /// The row whose snow is seen at this height of the screen.
    pub(super) fn row_at(&self, c: usize, y: f32) -> f32 {
        let n = self.rows as f32;
        let seen = (0..self.rows).rev().map(|r| (r as f32 + 0.5) / n).find(|z| self.skin(c, *z) <= y);
        seen.unwrap_or(0.5 / n)
    }

    pub(super) fn limit(&mut self, s: &Shelf, w: &Weather) {
        let n = self.depth.len();
        let most = if s.ground { DEEP } else { TOP } * w.depth * w.unit;
        self.most.clear();
        self.free.clear();
        for i in 0..n {
            let x = self.x + (i as f32 + 0.5) * self.column;
            let low = s.low.iter().filter(|(a, b, _)| x >= *a && x < *b).map(|l| l.2).fold(1.0, f32::min);
            self.free.push(low >= 1.0);
            // It thins out towards the ends of a window: from there it falls.
            let edge = if s.ground { 1.0 } else { (i.min(n - 1 - i) as f32 + 0.3) * COLUMN / 60.0 };
            self.most.push(most * low * (1.0 - (1.0 - edge.min(1.0)).powi(2)).sqrt());
        }
    }

    /// As long as this many columns, from now on.
    pub(super) fn stretch(&mut self, n: usize) {
        let old = self.columns();
        if n == old {
            return;
        }
        let mut cells = vec![0.0; n * self.rows];
        for r in 0..self.rows {
            let k = n.min(old);
            cells[r * n..r * n + k].copy_from_slice(&self.cells[r * old..r * old + k]);
        }
        self.cells = cells;
        self.depth.resize(n, 0.0);
        self.version += 1;
    }

    /// As high as this everywhere.
    pub(super) fn fill(&mut self, h: f32) {
        self.cells.fill(h);
        self.count();
    }

    pub(super) fn count(&mut self) {
        let n = self.columns();
        for (c, d) in self.depth.iter_mut().enumerate() {
            *d = (0..self.rows).map(|r| self.cells[r * n + c]).sum::<f32>() / self.rows as f32;
        }
        self.version += 1;
    }

    /// Calls `f` with the cells that touch a disc lying on it, and how close to its middle they are: 1 there, 0 at its edge. `r`
    /// is its radius, in pixels, both ways.
    fn around(&self, x: f32, z: f32, r: f32, mut f: impl FnMut(usize, f32)) {
        let n = self.columns();
        let deep = self.back / self.rows as f32;
        let (cx, cz) = ((x - self.x) / self.column - 0.5, z * self.rows as f32 - 0.5);
        let (rx, rz) = ((r / self.column).max(0.8), (r / deep).max(0.8));
        let from = |c: f32, r: f32| (c - r).ceil().max(0.0) as usize;
        let to = |c: f32, r: f32, n: usize| ((c + r).floor() as isize).min(n as isize - 1);
        for j in from(cz, rz) as isize..=to(cz, rz, self.rows) {
            for i in from(cx, rx) as isize..=to(cx, rx, n) {
                let d = ((i as f32 - cx) / rx).powi(2) + ((j as f32 - cz) / rz).powi(2);
                if d < 1.0 {
                    f(j as usize * n + i as usize, 1.0 - d);
                }
            }
        }
    }

    /// The bottom of a cell, in square pixels.
    fn floor(&self) -> f32 {
        self.column * self.back / self.rows as f32
    }

    /// A flake comes down. It stands for many that were too small to be drawn: for more of them where there is little yet, or one
    /// would wait minutes for enough to play with.
    pub(super) fn land(&mut self, x: f32, z: f32, r: f32) {
        let deep = self.at(x).map_or(0.0, |c| self.depth[c]) * COLUMN / self.column;
        let first = 1.0 + 4.0 * (1.0 - deep / FIRST).max(0.0);
        self.drop(x, z, 3.4 * self.column + r, self.back * r * r * 2.4 * first);
    }

    /// Adds this much snow around there, in cubic pixels. The deeper it already is, the less stays.
    pub(super) fn drop(&mut self, x: f32, z: f32, r: f32, snow: f32) {
        let (mut all, mut some) = (0.0, Vec::new());
        self.around(x, z, r, |i, k| {
            all += k;
            some.push((i, k));
        });
        let (n, each) = (self.columns(), snow / self.floor());
        for (i, k) in some {
            let most = self.most[i % n];
            let room = if most > 0.0 { 1.0 - self.cells[i] / (CROWN * most) } else { 0.0 };
            let new = each * k / all * room.clamp(0.0, 1.0);
            self.cells[i] += new;
            self.depth[i % n] += new / self.rows as f32;
        }
        self.version += 1;
    }

    /// Takes `share` of the snow around there, and says how much that was. A part of it, `aside`, is only pushed away.
    pub(super) fn take(&mut self, x: f32, z: f32, r: f32, share: f32, aside: f32) -> f32 {
        let (mut all, mut some) = (0.0, Vec::new());
        self.around(x, z, r, |i, k| some.push((i, k)));
        let n = self.columns();
        for (i, k) in some {
            // Flat at the bottom, with walls around.
            let out = self.cells[i] * share.clamp(0.0, 1.0) * (k * 2.2).min(1.0);
            self.cells[i] -= out;
            self.depth[i % n] = (self.depth[i % n] - out / self.rows as f32).max(0.0);
            all += out;
        }
        let pushed = all * aside;
        if pushed > 0.0 {
            let (mut sum, mut rim) = (0.0, Vec::new());
            self.around(x, z, r * 1.7, |i, k| {
                // The ring that starts where the hole ends.
                let k = if k < 0.65 { (k / 0.65).min(1.0) * (1.0 - k / 0.65).max(0.05) } else { 0.0 };
                sum += k;
                rim.push((i, k));
            });
            if sum > 0.0 {
                for (i, k) in rim {
                    let new = pushed * k / sum;
                    self.cells[i] += new;
                    self.depth[i % n] += new / self.rows as f32;
                }
            } else {
                all += pushed;
            }
        }
        self.version += 1;
        all * (1.0 - aside) * self.floor()
    }

    /// Keeps this much of it, and returns the rest as if it lay there too.
    pub(super) fn lose(&mut self, share: f32) -> Self {
        let mut lost = self.clone();
        lost.cells.iter_mut().for_each(|h| *h *= share);
        self.cells.iter_mut().for_each(|h| *h *= 1.0 - share);
        self.count();
        lost.count();
        lost
    }

    /// Its columns by packets of this many: where their middle is, how far below their crest the shelf is, and how much there is.
    pub(super) fn packets(&self, size: usize) -> impl Iterator<Item = (f32, f32, f32)> {
        self.depth.chunks(size).enumerate().map(move |(i, d)| {
            let snow = d.iter().sum::<f32>() * self.column * self.back;
            (self.x + (i as f32 + 0.5) * size as f32 * self.column, d.iter().copied().fold(0.0, f32::max), snow)
        })
    }

    /// As if it had snowed for long: 1 is as high as it gets.
    pub(super) fn cover(&mut self, share: f32) {
        let n = self.columns();
        for (i, h) in self.cells.iter_mut().enumerate() {
            let (c, r) = (i % n, i / n);
            let (x, z) = (self.x / self.column + c as f32, r as f32 * self.back / self.rows as f32 / self.column);
            // Heaped by a wind that has turned.
            let wave = 0.09 * (x * 0.085 + z * 0.12).sin() + 0.05 * (x * 0.21 - z * 0.33 + 1.0).sin() + 0.03 * (x * 0.47 + z * 0.4).sin();
            *h = self.most[c] * share * (0.86 + wave);
        }
        self.count();
    }

    pub(super) fn settle(&mut self, melting: bool) {
        let (n, rows) = (self.columns(), self.rows);
        let deep = self.back / rows as f32;
        let mut moved = 0.0f32;
        let mut slide = |cells: &mut [f32], a: usize, b: usize, steep: f32| {
            let d = cells[a] - cells[b];
            let slip = (d.abs() - steep).max(0.0) * 0.22 * d.signum() + d * 0.0012;
            cells[a] -= slip;
            cells[b] += slip;
            moved = moved.max(slip.abs());
        };
        for r in 0..rows {
            for c in 0..n {
                let i = r * n + c;
                if c + 1 < n {
                    slide(&mut self.cells, i, i + 1, STEEP * self.column);
                }
                if r + 1 < rows {
                    slide(&mut self.cells, i, i + n, STEEP * deep);
                }
            }
        }
        for (i, h) in self.cells.iter_mut().enumerate() {
            let most = self.most[i % n] * CROWN;
            let old = *h;
            if melting {
                *h = (*h * 0.955 - 0.06).max(0.0);
            } else if self.most[i % n] <= 0.0 && *h > 0.0 {
                // Something has come in front.
                *h = (*h * 0.4 - 0.1).max(0.0);
            } else if *h > most {
                *h += (most - *h) * 0.12;
            }
            moved = moved.max((old - *h).abs());
        }
        if moved > 0.004 {
            self.count();
        }
    }

    /// Its snow on the screen, cut into pieces of `together` columns, where there is enough to be taken.
    pub(super) fn pieces(&self, together: usize, least: f32, step: f32) -> Vec<Rect> {
        let mut all = Vec::new();
        for (i, (d, free)) in self.depth.chunks(together).zip(self.free.chunks(together)).enumerate() {
            let columns = (0..d.len()).filter(|k| free[*k] && d[*k] >= least).map(|k| i * together + k);
            let top = columns.map(|c| self.crest(c)).fold(self.y, f32::min);
            if top < self.y {
                // In steps, or it would change with each flake.
                let deep = ((self.y - top) / step).ceil() * step;
                all.push(Rect::new(self.x + (i * together) as f32 * self.column, self.y - deep, d.len() as f32 * self.column, deep));
            }
        }
        all
    }

    pub(super) fn bare(&self) -> bool {
        self.depth.iter().all(|d| *d < 0.5)
    }
}
