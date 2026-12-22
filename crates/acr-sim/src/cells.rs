//! A dense index of points by 128 px cell (ACR, not in the original): the placement checks
//! of new fields and of the AI's buildings look at the cells around a spot instead of
//! scanning every object of the map ([`crate::world::SpacingIndex`],
//! [`crate::sprite::SpriteCells`]).

use serde::{Deserialize, Serialize};
/// Keys (list indices) by the 128 px cell of their point.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellGrid {
    cols: i32,
    rows: i32,
    cells: Vec<Vec<u32>>,
    /// Keys whose point lies outside the grid, with their cell: every query checks them.
    outside: Vec<(i32, i32, u32)>,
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
            self.cells[(cx + cy * self.cols) as usize].push(key as u32);
        } else {
            self.outside.push((cx, cy, key as u32));
        }
    }

    /// Calls `f` with the keys in the cells at most `n` cells from the cell of `(x, y)` (px)
    /// until it returns true, and returns whether it did.
    pub fn any_near(&self, x: i32, y: i32, n: i32, mut f: impl FnMut(usize) -> bool) -> bool {
        let (cx, cy) = (x >> 7, y >> 7);
        let (x0, x1) = ((cx - n).max(0), (cx + n).min(self.cols - 1));
        if x0 <= x1 {
            for gy in (cy - n).max(0)..=(cy + n).min(self.rows - 1) {
                let row = (gy * self.cols) as usize;
                for cell in &self.cells[row + x0 as usize..=row + x1 as usize] {
                    if cell.iter().any(|&k| f(k as usize)) {
                        return true;
                    }
                }
            }
        }
        self.outside.iter().any(|&(ox, oy, k)| (ox - cx).abs() <= n && (oy - cy).abs() <= n && f(k as usize))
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
            grid.any_near(x, y, n, |k| {
                got.push(k);
                false
            });
            got.sort_unstable();
            let want: Vec<usize> = (0..points.len())
                .filter(|&k| ((points[k].0 >> 7) - (x >> 7)).abs() <= n && ((points[k].1 >> 7) - (y >> 7)).abs() <= n)
                .collect();
            assert_eq!(got, want, "around ({x}, {y}) within {n}");
        }
    }
}
