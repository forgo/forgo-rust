//! [`Stack`]: a stack that keeps its first items inline, for the parser's
//! working stacks (most documents never allocate for them).

use std::ops::Deref;

/// A stack whose first `N` items live inline; past that, all of them move
/// to the heap (once: it stays there).
pub(crate) struct Stack<T: Copy + Default, const N: usize> {
    inline: [T; N],
    len: usize,
    /// Every item, once there are more than `N`.
    heap: Option<Vec<T>>,
}

impl<T: Copy + Default, const N: usize> Stack<T, N> {
    pub(crate) fn new() -> Self {
        Stack {
            inline: [T::default(); N],
            len: 0,
            heap: None,
        }
    }

    #[inline]
    pub(crate) fn push(&mut self, v: T) {
        match &mut self.heap {
            Some(heap) => heap.push(v),
            None if self.len < N => self.inline[self.len] = v,
            None => {
                let mut heap = Vec::with_capacity(2 * N);
                heap.extend_from_slice(&self.inline);
                heap.push(v);
                self.heap = Some(heap);
            }
        }
        self.len += 1;
    }

    #[inline]
    pub(crate) fn truncate(&mut self, len: usize) {
        if len < self.len {
            self.len = len;
            if let Some(heap) = &mut self.heap {
                heap.truncate(len);
            }
        }
    }
}

impl<T: Copy + Default, const N: usize> Deref for Stack<T, N> {
    type Target = [T];

    #[inline]
    fn deref(&self) -> &[T] {
        match &self.heap {
            Some(heap) => heap,
            None => &self.inline[..self.len],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spills_to_the_heap_past_its_inline_room() {
        let mut s: Stack<u32, 2> = Stack::new();
        s.push(1);
        s.push(2);
        assert_eq!(&*s, [1, 2]);
        assert!(s.heap.is_none());
        s.push(3);
        assert_eq!(&*s, [1, 2, 3]);
        s.truncate(1);
        assert_eq!(&*s, [1]);
        s.push(4);
        assert_eq!(&*s, [1, 4]);
        assert_eq!(s.len(), 2);
    }
}
