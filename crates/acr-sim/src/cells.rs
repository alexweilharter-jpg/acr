//! A dense index of points by 128 px cell (ACR, not in the original): the placement checks
//! of new fields and of the AI's buildings look at the cells around a spot instead of
//! scanning every object of the map ([`crate::world::SpacingIndex`],
//! [`crate::sprite::SpriteCells`]).

use serde::{Deserialize, Serialize};

/// A point `(x, y)` (px) and its key.
type Entry = (i32, i32, u32);

/// Points and their keys (list indices) by 128 px cell. The points lie in the cells, so that a
/// search reads the lists only for the few keys that are near enough.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellGrid {
    cols: i32,
    rows: i32,
    cells: Vec<Vec<Entry>>,
    /// Points outside the grid: every query checks them.
    outside: Vec<Entry>,
}

impl CellGrid {
    /// A grid covering `width × height` px from the origin.
    pub fn new(width: i32, height: i32) -> Self {
        let (cols, rows) = ((width.max(0) >> 7) + 1, (height.max(0) >> 7) + 1);
        Self { cols, rows, cells: vec![Vec::new(); (cols * rows) as usize], outside: Vec::new() }
    }

    pub fn insert(&mut self, x: i32, y: i32, key: usize) {
        let (cx, cy) = (x >> 7, y >> 7);
        if (0..self.cols).contains(&cx) && (0..self.rows).contains(&cy) {
            self.cells[(cx + cy * self.cols) as usize].push((x, y, key as u32));
        } else {
            self.outside.push((x, y, key as u32));
        }
    }

    /// Takes `key`, inserted at `(x, y)`, out again.
    pub fn remove(&mut self, x: i32, y: i32, key: usize) {
        let (cx, cy) = (x >> 7, y >> 7);
        if (0..self.cols).contains(&cx) && (0..self.rows).contains(&cy) {
            self.cells[(cx + cy * self.cols) as usize].retain(|e| e.2 != key as u32);
        } else {
            self.outside.retain(|e| e.2 != key as u32);
        }
    }

    /// Calls `f(key, x, y)` for the points in the cells at most `n` cells from the cell of
    /// `(x, y)` (px) until it returns true, and returns whether it did. The cell itself comes
    /// first: what is in the way of a spot is mostly next to it.
    pub fn any_near(&self, x: i32, y: i32, n: i32, mut f: impl FnMut(usize, i32, i32) -> bool) -> bool {
        let (cx, cy) = (x >> 7, y >> 7);
        let mut any = |list: &[Entry]| list.iter().any(|&(px, py, k)| f(k as usize, px, py));
        let own = (n >= 0 && (0..self.cols).contains(&cx) && (0..self.rows).contains(&cy))
            .then(|| (cx + cy * self.cols) as usize);
        if own.is_some_and(|own| any(&self.cells[own])) {
            return true;
        }
        let (x0, x1) = ((cx - n).max(0), (cx + n).min(self.cols - 1));
        if x0 <= x1 {
            for gy in (cy - n).max(0)..=(cy + n).min(self.rows - 1) {
                let row = (gy * self.cols) as usize;
                for cell in row + x0 as usize..=row + x1 as usize {
                    if Some(cell) != own && any(&self.cells[cell]) {
                        return true;
                    }
                }
            }
        }
        self.outside
            .iter()
            .any(|&(px, py, k)| ((px >> 7) - cx).abs() <= n && ((py >> 7) - cy).abs() <= n && f(k as usize, px, py))
    }

    /// Calls `f(key, x, y)` for the points in the cells exactly `r` cells (the larger of columns
    /// and rows) from the cell of `(x, y)` (px).
    pub fn in_ring(&self, x: i32, y: i32, r: i32, mut f: impl FnMut(usize, i32, i32)) {
        let (cx, cy) = (x >> 7, y >> 7);
        for gy in (cy - r).max(0)..=(cy + r).min(self.rows - 1) {
            // Whole rows at the top and the bottom, else the two ends.
            let step = if (gy - cy).abs() == r { 1 } else { 2 * r };
            let mut gx = cx - r;
            while gx <= cx + r {
                if (0..self.cols).contains(&gx) {
                    self.cells[(gx + gy * self.cols) as usize].iter().for_each(|&(px, py, k)| f(k as usize, px, py));
                }
                gx += step.max(1);
            }
        }
        for &(px, py, k) in &self.outside {
            if ((px >> 7) - cx).abs().max(((py >> 7) - cy).abs()) == r {
                f(k as usize, px, py);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CellGrid;

    /// The same keys as a scan of the cells, inside the grid, on its edge and outside.
    #[test]
    fn finds_what_a_scan_of_the_cells_finds() {
        let points: Vec<(i32, i32)> = (0..400).map(|i| ((i * 97) % 1500 - 200, (i * 61) % 1300 - 150)).collect();
        let mut grid = CellGrid::new(1024, 1024);
        for (k, &(x, y)) in points.iter().enumerate() {
            grid.insert(x, y, k);
        }
        for &(x, y, n) in &[(0, 0, 1), (500, 500, 2), (1023, 1023, 1), (-100, 1200, 3), (700, 40, 0)] {
            let mut got = Vec::new();
            grid.any_near(x, y, n, |k, px, py| {
                assert_eq!((px, py), points[k]);
                got.push(k);
                false
            });
            got.sort_unstable();
            let want: Vec<usize> = (0..points.len())
                .filter(|&k| ((points[k].0 >> 7) - (x >> 7)).abs() <= n && ((points[k].1 >> 7) - (y >> 7)).abs() <= n)
                .collect();
            assert_eq!(got, want, "around ({x}, {y}) within {n}");
            let mut rings = Vec::new();
            for r in 0..=n {
                let before = rings.len();
                grid.in_ring(x, y, r, |k, px, py| {
                    assert_eq!((px, py), points[k]);
                    rings.push(k);
                });
                let at = |k: usize| {
                    let (px, py) = points[k];
                    ((px >> 7) - (x >> 7)).abs().max(((py >> 7) - (y >> 7)).abs())
                };
                assert!(rings[before..].iter().all(|&k| at(k) == r), "ring {r} around ({x}, {y})");
            }
            rings.sort_unstable();
            assert_eq!(rings, want, "the rings around ({x}, {y}) up to {n}");
        }
        for (k, &(x, y)) in points.iter().enumerate().filter(|(k, _)| k % 3 != 0) {
            grid.remove(x, y, k);
        }
        let mut left = Vec::new();
        grid.any_near(500, 500, 99, |k, _, _| {
            left.push(k);
            false
        });
        left.sort_unstable();
        assert!(left.iter().copied().eq((0..points.len()).step_by(3)));
    }
}
