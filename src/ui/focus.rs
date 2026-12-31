//! Which tile is selected, as pure logic.

/// Rows from top to bottom. A row without items is skipped.
pub const ROWS: usize = 5;
pub const TOP: usize = 0;
pub const RECENT: usize = 1;
pub const APPS: usize = 2;
pub const GAMES: usize = 3;
pub const SETTINGS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Focus {
    pub row: usize,
    /// Each row remembers its own column.
    pub cols: [usize; ROWS],
}

impl Focus {
    pub fn new(lens: [usize; ROWS]) -> Self {
        Focus {
            row: if lens[RECENT] > 0 { RECENT } else { APPS },
            cols: [0; ROWS],
        }
    }

    pub fn col(&self) -> usize {
        self.cols[self.row]
    }

    pub fn set(&mut self, row: usize, col: usize) {
        self.row = row;
        self.cols[row] = col;
    }

    pub fn step(&mut self, dir: Dir, lens: [usize; ROWS]) {
        self.clamp(lens);
        match dir {
            Dir::Left => self.cols[self.row] = self.col().saturating_sub(1),
            Dir::Right => {
                self.cols[self.row] = (self.col() + 1).min(lens[self.row].saturating_sub(1))
            }
            Dir::Up => {
                if let Some(r) = (0..self.row).rev().find(|&r| lens[r] > 0) {
                    self.row = r;
                }
            }
            Dir::Down => {
                if let Some(r) = (self.row + 1..ROWS).find(|&r| lens[r] > 0) {
                    self.row = r;
                }
            }
        }
        self.clamp(lens);
    }

    /// Keeps the selection valid when rows change size.
    pub fn clamp(&mut self, lens: [usize; ROWS]) {
        for (col, len) in self.cols.iter_mut().zip(lens) {
            *col = (*col).min(len.saturating_sub(1));
        }
        if lens[self.row] == 0 {
            self.row = APPS;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_recent_row_is_skipped() {
        let lens = [1, 0, 10, 0, 4];
        let mut f = Focus::new(lens);
        assert_eq!(f.row, APPS);
        f.step(Dir::Up, lens);
        assert_eq!(f.row, TOP);
        f.step(Dir::Down, lens);
        assert_eq!(f.row, APPS);
    }

    #[test]
    fn columns_are_clamped_and_remembered() {
        let lens = [1, 2, 10, 0, 4];
        let mut f = Focus::new(lens);
        f.set(APPS, 7);
        f.step(Dir::Down, lens);
        f.step(Dir::Right, lens);
        assert_eq!((f.row, f.col()), (SETTINGS, 1));
        f.step(Dir::Up, lens);
        assert_eq!((f.row, f.col()), (APPS, 7));
        f.step(Dir::Up, lens);
        f.step(Dir::Right, lens);
        f.step(Dir::Right, lens);
        assert_eq!((f.row, f.col()), (RECENT, 1));
    }

    #[test]
    fn edges_do_not_wrap() {
        let lens = [1, 0, 3, 0, 4];
        let mut f = Focus::new(lens);
        f.step(Dir::Left, lens);
        assert_eq!(f.col(), 0);
        f.set(SETTINGS, 3);
        f.step(Dir::Right, lens);
        f.step(Dir::Down, lens);
        assert_eq!((f.row, f.col()), (SETTINGS, 3));
    }
}
