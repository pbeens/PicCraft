//! Gives large pieces of memory straight back to macOS once they are freed.
//!
//! macOS's own `malloc` keeps them for later. After a few full-size photos that was over 2 GB which
//! PicCraft no longer used, but which still counted as its own. Asking for it back
//! (`malloc_zone_pressure_relief`) does nothing. Windows and Linux return large pieces by themselves.

use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::{c_int, c_void};

/// From this size, pieces come from the system one by one. Smaller ones, such as those used to draw
/// a preview-size photo while a slider moves (36 MB), are quicker to use again than to ask for.
const LARGE: usize = 40 << 20;
/// Pieces start at a page, which is at least this large on every Mac.
const PAGE: usize = 4096;

const PROT_READ_WRITE: c_int = 1 | 2;
const MAP_PRIVATE_ANON: c_int = 0x0002 | 0x1000;

extern "C" {
    fn mmap(at: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, offset: i64) -> *mut c_void;
    fn munmap(at: *mut c_void, len: usize) -> c_int;
}

pub struct LargeMemory;

/// Depends on nothing but the layout, so a piece is always freed the way it was made.
fn is_large(layout: &Layout) -> bool {
    layout.size() >= LARGE && layout.align() <= PAGE
}

// SAFETY: every piece is made and freed by the same one of `System` and `mmap`, as `is_large` gives
// the same answer both times. `mmap` gives zeroed memory of its own, and never null unless it failed.
unsafe impl GlobalAlloc for LargeMemory {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !is_large(&layout) { return System.alloc(layout); }
        let made = mmap(std::ptr::null_mut(), layout.size(), PROT_READ_WRITE, MAP_PRIVATE_ANON, -1, 0);
        if made as isize == -1 { std::ptr::null_mut() } else { made.cast() }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if is_large(&layout) { self.alloc(layout) } else { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, piece: *mut u8, layout: Layout) {
        if is_large(&layout) { munmap(piece.cast(), layout.size()); } else { System.dealloc(piece, layout); }
    }

    unsafe fn realloc(&self, piece: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // The caller promises that `size` makes a valid layout with this alignment.
        let new = Layout::from_size_align_unchecked(size, layout.align());
        if !is_large(&layout) && !is_large(&new) { return System.realloc(piece, layout, size); }
        let made = self.alloc(new);
        if !made.is_null() {
            std::ptr::copy_nonoverlapping(piece, made, layout.size().min(size));
            self.dealloc(piece, layout);
        }
        made
    }
}

#[cfg(test)]
mod tests {
    use super::LARGE;

    #[test]
    fn a_piece_keeps_its_contents_as_it_grows_and_shrinks_past_the_limit() {
        let mut v: Vec<u8> = (0..LARGE - 1000).map(|i| i as u8).collect();
        let right = |v: &[u8]| v.iter().enumerate().step_by(997).all(|(i, b)| *b == i as u8);
        v.reserve_exact(2000);
        v.extend((LARGE - 1000..LARGE + 1000).map(|i| i as u8));
        assert!(v.capacity() >= LARGE && right(&v));
        v.reserve_exact(LARGE);
        assert!(right(&v));
        v.truncate(5000);
        v.shrink_to_fit();
        assert!(v.len() == 5000 && right(&v));
        assert!(vec![0u8; LARGE + 1].iter().all(|b| *b == 0));
    }
}
