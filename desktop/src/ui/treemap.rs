//! Squarified treemap layout (Bruls, Huizing and van Wijk): splits a box into one rectangle
//! per value, each with an area in proportion to its value and as close to a square as it
//! can be, so small items stay easy to point at and to read.

/// A rectangle in the units of the box it was laid out in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// One rectangle per value, in the same order, inside a box of `width` × `height`.
/// Values should come biggest first; a value of 0 gets an empty rectangle.
pub fn squarify(values: &[u64], width: f32, height: f32) -> Vec<Rect> {
    let mut out = vec![Rect::default(); values.len()];
    let total: f64 = values.iter().map(|v| *v as f64).sum();
    if total <= 0.0 || width <= 0.0 || height <= 0.0 {
        return out;
    }
    let scale = f64::from(width) * f64::from(height) / total;
    let areas: Vec<f64> = values.iter().map(|v| *v as f64 * scale).collect();
    let mut free = Rect {
        x: 0.0,
        y: 0.0,
        w: width,
        h: height,
    };
    let mut start = 0;
    while start < areas.len() {
        let end = row_end(&areas, start, f64::from(free.w.min(free.h)));
        free = place_row(&areas, start..end, free, &mut out);
        start = end;
    }
    out
}

/// Where the row that starts at `start` should end: it grows while that makes its worst
/// rectangle more square.
fn row_end(areas: &[f64], start: usize, side: f64) -> usize {
    let mut end = start + 1;
    let mut best = worst_ratio(&areas[start..end], side);
    while end < areas.len() {
        let next = worst_ratio(&areas[start..=end], side);
        if next > best {
            break;
        }
        best = next;
        end += 1;
    }
    end
}

/// The most stretched rectangle a row of `areas` would hold along a side of `side`.
fn worst_ratio(areas: &[f64], side: f64) -> f64 {
    let sum: f64 = areas.iter().sum();
    let largest = areas.iter().copied().fold(0.0, f64::max);
    let smallest = areas.iter().copied().fold(f64::INFINITY, f64::min);
    if sum <= 0.0 || smallest <= 0.0 {
        return f64::INFINITY;
    }
    let side2 = side * side;
    let sum2 = sum * sum;
    (side2 * largest / sum2).max(sum2 / (side2 * smallest))
}

/// Lays one row along the shorter side of `free` and returns what is left of it.
fn place_row(areas: &[f64], row: std::ops::Range<usize>, free: Rect, out: &mut [Rect]) -> Rect {
    let sum: f64 = areas[row.clone()].iter().sum();
    if free.w >= free.h {
        // A column on the left.
        let column = (sum / f64::from(free.h).max(f64::EPSILON)) as f32;
        let mut y = free.y;
        for index in row {
            let h = (areas[index] / f64::from(column).max(f64::EPSILON)) as f32;
            out[index] = Rect {
                x: free.x,
                y,
                w: column,
                h,
            };
            y += h;
        }
        Rect {
            x: free.x + column,
            w: (free.w - column).max(0.0),
            ..free
        }
    } else {
        // A row along the top.
        let band = (sum / f64::from(free.w).max(f64::EPSILON)) as f32;
        let mut x = free.x;
        for index in row {
            let w = (areas[index] / f64::from(band).max(f64::EPSILON)) as f32;
            out[index] = Rect {
                x,
                y: free.y,
                w,
                h: band,
            };
            x += w;
        }
        Rect {
            y: free.y + band,
            h: (free.h - band).max(0.0),
            ..free
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(r: &Rect) -> f32 {
        r.w * r.h
    }

    #[test]
    fn areas_follow_the_values_and_fill_the_box() {
        let values = [600, 300, 60, 30, 10];
        let rects = squarify(&values, 160.0, 100.0);
        let total: f32 = rects.iter().map(area).sum();
        assert!((total - 16_000.0).abs() < 1.0);
        for (rect, value) in rects.iter().zip(values) {
            assert!((area(rect) - value as f32 * 16.0).abs() < 1.0);
        }
    }

    #[test]
    fn rectangles_stay_inside_and_never_overlap() {
        let values = [50, 40, 30, 20, 10, 5, 5, 1];
        let rects = squarify(&values, 120.0, 80.0);
        for (i, a) in rects.iter().enumerate() {
            assert!(a.x >= -0.01 && a.y >= -0.01);
            assert!(a.x + a.w <= 120.01 && a.y + a.h <= 80.01);
            for b in &rects[i + 1..] {
                let overlap_w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
                let overlap_h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
                assert!(overlap_w <= 0.01 || overlap_h <= 0.01);
            }
        }
    }

    #[test]
    fn nothing_to_show_gives_empty_rectangles() {
        assert_eq!(squarify(&[0, 0], 10.0, 10.0), vec![Rect::default(); 2]);
        assert!(squarify(&[], 10.0, 10.0).is_empty());
    }

    #[test]
    fn one_value_takes_the_whole_box() {
        let rects = squarify(&[42], 30.0, 20.0);
        assert_eq!(
            rects[0],
            Rect {
                x: 0.0,
                y: 0.0,
                w: 30.0,
                h: 20.0
            }
        );
    }
}
