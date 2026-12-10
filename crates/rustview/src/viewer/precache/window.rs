//! Which files of a paging list are decoded ahead, in which order (pure). The shown file comes first (it stays cached, so
//! stepping back to it is instant), then the next `count` files in the direction the user pages in, then the `count` files
//! on the other side, each side from near to far. Only pictures are listed: a video's player starts on its own.

/// The positions to hold, in priority order. `shown` = the shown file's position, `len` = the list's length, `backward` = the
/// user paged back last, `is_picture` tells pictures from videos.
pub fn positions(
    shown: usize,
    len: usize,
    count: usize,
    backward: bool,
    is_picture: impl Fn(usize) -> bool,
) -> Vec<usize> {
    if shown >= len {
        return Vec::new();
    }
    let ahead = (shown + 1..len).filter(|&p| is_picture(p)).take(count);
    let behind = (0..shown).rev().filter(|&p| is_picture(p)).take(count);
    let mut wanted: Vec<usize> = Vec::with_capacity(2 * count + 1);
    if is_picture(shown) {
        wanted.push(shown);
    }
    if backward {
        wanted.extend(behind);
        wanted.extend(ahead);
    } else {
        wanted.extend(ahead);
        wanted.extend(behind);
    }
    wanted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_direction_of_paging_comes_first_then_the_other_side() {
        let all = |_| true;
        assert_eq!(positions(5, 20, 3, false, all), [5, 6, 7, 8, 4, 3, 2]);
        assert_eq!(positions(5, 20, 3, true, all), [5, 4, 3, 2, 6, 7, 8]);
        assert_eq!(positions(0, 3, 10, false, all), [0, 1, 2]);
        assert_eq!(positions(2, 3, 10, false, all), [2, 1, 0]);
        assert_eq!(positions(1, 4, 0, false, all), [1]);
        assert_eq!(positions(4, 4, 3, false, all), Vec::<usize>::new());
    }

    #[test]
    fn videos_are_skipped_and_do_not_count() {
        // 2 and 6 are videos: the three pictures ahead of 1 are 3, 4 and 5.
        let picture = |p| p != 2 && p != 6;
        assert_eq!(positions(1, 10, 3, false, picture), [1, 3, 4, 5, 0]);
        assert_eq!(positions(2, 10, 2, false, picture), [3, 4, 1, 0]);
    }
}
