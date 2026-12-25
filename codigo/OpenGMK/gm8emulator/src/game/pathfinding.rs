use crate::{
    asset::path::{Path, Point},
    instance::Instance,
    math::Real,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct PotentialStepSettings {
    pub max_rotation: Real,
    pub rotate_step: Real,
    pub check_distance: Real,
    pub rotate_on_spot: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MpGrid {
    mpgrid: Vec<Vec<i32>>,
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) hcells: usize,
    pub(crate) vcells: usize,
    pub(crate) cellwidth: i32,
    pub(crate) cellheight: i32,
}

#[derive(Debug)]
pub enum Error {
    NonexistentStructure(i32),
}

impl From<Error> for String {
    fn from(e: Error) -> Self {
        match e {
            Error::NonexistentStructure(id) => format!("mp_grid with index {} does not exist", id),
        }
    }
}

impl Default for PotentialStepSettings {
    fn default() -> Self {
        PotentialStepSettings {
            max_rotation: 30.0.into(),
            rotate_step: 10.0.into(),
            check_distance: 3.0.into(),
            rotate_on_spot: true,
        }
    }
}

impl MpGrid {
    pub fn new(left: i32, top: i32, hcells: usize, vcells: usize, cellwidth: i32, cellheight: i32) -> Self {
        let mpgrid = vec![vec![0; vcells]; hcells];
        Self { mpgrid, left, top, hcells, vcells, cellwidth, cellheight }
    }

    // This will panic on OOB, so make sure you check bounds before calling
    pub fn get(&self, x: usize, y: usize) -> i32 {
        self.mpgrid[x][y]
    }

    // This will panic on OOB, so make sure you check bounds before calling
    pub fn set(&mut self, x: usize, y: usize, val: i32) {
        self.mpgrid[x][y] = val;
    }
}

/// Finds a path through an mp_grid, like GM8's mp_grid_path.
/// Returns the path points (exact start, centres of intermediate cells, exact goal),
/// or None if the start or goal is outside the grid or blocked, or no path exists.
/// Diagonal moves are only taken when both neighbouring orthogonal cells are free.
pub fn grid_path(
    grid: &MpGrid,
    xstart: f64,
    ystart: f64,
    xgoal: f64,
    ygoal: f64,
    allowdiag: bool,
) -> Option<Vec<(f64, f64)>> {
    use std::{cmp::Reverse, collections::BinaryHeap};
    let (w, h) = (grid.hcells as i64, grid.vcells as i64);
    if w == 0 || h == 0 || grid.cellwidth <= 0 || grid.cellheight <= 0 {
        return None
    }
    let to_cell = |x: f64, y: f64| -> Option<(i64, i64)> {
        let cx = ((x - f64::from(grid.left)) / f64::from(grid.cellwidth)).floor() as i64;
        let cy = ((y - f64::from(grid.top)) / f64::from(grid.cellheight)).floor() as i64;
        if cx >= 0 && cy >= 0 && cx < w && cy < h { Some((cx, cy)) } else { None }
    };
    let free = |cx: i64, cy: i64| cx >= 0 && cy >= 0 && cx < w && cy < h && grid.get(cx as usize, cy as usize) >= 0;
    let start = to_cell(xstart, ystart)?;
    let goal = to_cell(xgoal, ygoal)?;
    if !free(start.0, start.1) || !free(goal.0, goal.1) {
        return None
    }

    let idx = |c: (i64, i64)| (c.1 * w + c.0) as usize;
    let mut dist = vec![u64::MAX; (w * h) as usize];
    let mut prev = vec![usize::MAX; (w * h) as usize];
    let mut heap = BinaryHeap::new();
    dist[idx(start)] = 0;
    heap.push(Reverse((0u64, start.0, start.1)));
    const DIRS: [(i64, i64); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];
    while let Some(Reverse((d, cx, cy))) = heap.pop() {
        if (cx, cy) == goal {
            break
        }
        if d > dist[idx((cx, cy))] {
            continue
        }
        for (i, &(dx, dy)) in DIRS.iter().enumerate() {
            let diag = i >= 4;
            if diag && (!allowdiag || !free(cx + dx, cy) || !free(cx, cy + dy)) {
                continue
            }
            let (nx, ny) = (cx + dx, cy + dy);
            if !free(nx, ny) {
                continue
            }
            let nd = d + if diag { 14 } else { 10 };
            let ni = idx((nx, ny));
            if nd < dist[ni] {
                dist[ni] = nd;
                prev[ni] = idx((cx, cy));
                heap.push(Reverse((nd, nx, ny)));
            }
        }
    }
    if dist[idx(goal)] == u64::MAX {
        return None
    }

    // walk back from the goal
    let mut cells = Vec::new();
    let mut cur = idx(goal);
    while cur != idx(start) {
        cells.push(cur);
        cur = prev[cur];
    }
    cells.reverse();

    let mut points = vec![(xstart, ystart)];
    if !cells.is_empty() {
        for &c in &cells[..cells.len() - 1] {
            let (cx, cy) = ((c as i64 % w) as f64, (c as i64 / w) as f64);
            points.push((
                f64::from(grid.left) + (cx + 0.5) * f64::from(grid.cellwidth),
                f64::from(grid.top) + (cy + 0.5) * f64::from(grid.cellheight),
            ));
        }
    }
    points.push((xgoal, ygoal));
    Some(points)
}

/// Performs a step straight towards the given destination, stopping when a wall is reached.
/// Returns true if the goal was reached, and false otherwise.
pub fn linear_step(x: Real, y: Real, step_size: Real, instance: &Instance, coll: impl Fn() -> bool) -> bool {
    let old_x = instance.x.get();
    let old_y = instance.y.get();
    if old_x == x && old_y == y {
        return true
    }
    let xdist = x - old_x;
    let ydist = y - old_y;
    let distance = xdist.into_inner().hypot(ydist.into());
    let (new_x, new_y) = if distance <= step_size.into() {
        (x, y)
    } else {
        (old_x + step_size * xdist / distance.into(), old_y + step_size * ydist / distance.into())
    };
    instance.x.set(new_x);
    instance.y.set(new_y);
    instance.bbox_is_stale.set(true);
    if coll() {
        instance.x.set(old_x);
        instance.y.set(old_y);
        instance.bbox_is_stale.set(true);
    } else {
        instance.set_direction(-ydist.arctan2(xdist).to_degrees());
    }
    distance <= step_size.into()
}

/// Performs a step towards the given destination. When a wall is reached, it will try to go around it.
/// Returns true if the goal was reached, and false otherwise.
pub fn potential_step(
    x: Real,
    y: Real,
    step_size: Real,
    settings: &PotentialStepSettings,
    instance: &Instance,
    coll: impl Fn() -> bool,
) -> bool {
    let old_x = instance.x.get();
    let old_y = instance.y.get();
    if old_x == x && old_y == y {
        return true
    }
    // try to move into the given position, if it's colliding move back, return true if successful
    let try_move = |x, y| {
        instance.x.set(x);
        instance.y.set(y);
        instance.bbox_is_stale.set(true);
        if coll() {
            instance.x.set(old_x);
            instance.y.set(old_y);
            instance.bbox_is_stale.set(true);
            false
        } else {
            true
        }
    };
    let distance = (old_x - x).into_inner().hypot((old_y - y).into());
    let direction = (old_y - y).arctan2(x - old_x).to_degrees().rem_euclid(360.into());
    if distance > step_size.into_inner() {
        let mut res = false;
        // start looking right at the destination, then check to the right and left in steps
        for angle_diff in std::iter::successors(Some(Real::from(0)), |&angle_diff| {
            if angle_diff <= 0.into() {
                Some(-angle_diff + settings.rotate_step).filter(|&x| x < 180.into())
            } else {
                Some(-angle_diff)
            }
        }) {
            let direction = (direction - angle_diff).rem_euclid(360.into());
            // ignore if this would cause a bigger rotation than the maximum
            let dir_change = (direction - instance.direction.get()).rem_euclid(360.into());
            if dir_change <= settings.max_rotation || dir_change >= Real::from(360) - settings.max_rotation {
                let dir_rad = direction.to_radians();
                let x_step = step_size * dir_rad.cos();
                let y_step = -step_size * dir_rad.sin();
                // check a bit further ahead before checking the position we will be moving into
                if try_move(old_x + x_step * settings.check_distance, old_y + y_step * settings.check_distance) {
                    if try_move(old_x + x_step, old_y + y_step) {
                        instance.direction.set(direction);
                        res = true;
                        break
                    } else {
                        // the position will be ahead, so put it back where it was
                        instance.x.set(old_x);
                        instance.y.set(old_y);
                        // no need to set bbox_stale as this was set in try_move already
                    }
                }
            }
        }
        if !res && settings.rotate_on_spot {
            instance.direction.set(instance.direction.get() + settings.max_rotation);
        }
        res
    } else {
        let res = try_move(x, y);
        if res {
            instance.direction.set(direction);
        }
        res
    }
}

#[derive(PartialEq, Eq)]
pub enum PathGenResult {
    Done,
    Failed,
    NotDone,
}

pub fn make_path(inst: &Instance, path: &mut Path, func: impl Fn(&Instance) -> PathGenResult) -> bool {
    let (old_x, old_y, old_direction) = (inst.x.get(), inst.y.get(), inst.direction.get());
    path.curve = false;
    path.closed = false;
    path.points.clear();
    let mut result = PathGenResult::NotDone;
    while result == PathGenResult::NotDone {
        result = func(inst);
        path.points.push(Point { x: inst.x.get(), y: inst.y.get(), speed: 100.into() });
    }
    path.update();
    inst.x.set(old_x);
    inst.y.set(old_y);
    inst.set_direction(old_direction);
    inst.bbox_is_stale.set(true);
    result == PathGenResult::Done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_path_goes_around_wall() {
        // 5x5 grid of 10px cells, vertical wall at column 2 except the bottom row
        let mut g = MpGrid::new(0, 0, 5, 5, 10, 10);
        for y in 0..4 {
            g.set(2, y, -1);
        }
        let p = grid_path(&g, 5.0, 5.0, 45.0, 5.0, false).expect("path");
        assert_eq!(p.first(), Some(&(5.0, 5.0)));
        assert_eq!(p.last(), Some(&(45.0, 5.0)));
        // must pass through the gap at (2,4) -> centre (25,45)
        assert!(p.contains(&(25.0, 45.0)));
        // no path when goal is blocked
        assert!(grid_path(&g, 5.0, 5.0, 25.0, 5.0, true).is_none());
        // diagonal path is shorter
        let d = grid_path(&g, 5.0, 5.0, 45.0, 5.0, true).expect("path");
        assert!(d.len() < p.len());
    }
}
