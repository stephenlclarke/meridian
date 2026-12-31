use std::sync::Arc;

/// Immutable completed chunks are shared across prospective flight steps. Only the
/// current, fixed-size tail is cloned for a normal append or held-control extension.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ChunkLog<T, const N: usize> {
    pub(crate) completed: Arc<Vec<Arc<Vec<T>>>>,
    tail: Arc<Vec<T>>,
    len: usize,
}
impl<T, const N: usize> Default for ChunkLog<T, N> {
    fn default() -> Self {
        Self {
            completed: Arc::new(Vec::new()),
            tail: Arc::new(Vec::new()),
            len: 0,
        }
    }
}
impl<T, const N: usize> ChunkLog<T, N> {
    pub(crate) fn len(&self) -> usize {
        self.len
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub(crate) fn chunks(&self) -> impl Iterator<Item = &[T]> {
        self.completed
            .iter()
            .map(|chunk| chunk.as_slice())
            .chain(std::iter::once(self.tail.as_slice()))
            .filter(|chunk| !chunk.is_empty())
    }
    pub(crate) fn iter(&self) -> impl DoubleEndedIterator<Item = &T> + ExactSizeIterator {
        self.iter_from(0)
    }
    /// Start at the new records without visiting the prefix on every flight tick.
    pub(crate) fn iter_from(
        &self,
        first: usize,
    ) -> impl DoubleEndedIterator<Item = &T> + ExactSizeIterator {
        (first..self.len).map(|index| &self[index])
    }
    pub(crate) fn last(&self) -> Option<&T> {
        self.tail.last()
    }
}
impl<T: Clone, const N: usize> ChunkLog<T, N> {
    pub(crate) fn push(&mut self, value: T) {
        if self.tail.len() == N {
            Arc::make_mut(&mut self.completed).push(self.tail.clone());
            self.tail = Arc::new(Vec::new());
        }
        Arc::make_mut(&mut self.tail).push(value);
        self.len += 1;
    }
    pub(crate) fn last_mut(&mut self) -> Option<&mut T> {
        Arc::make_mut(&mut self.tail).last_mut()
    }
    pub(crate) fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        if index >= self.len {
            return None;
        }
        if index / N < self.completed.len() {
            let chunks = Arc::make_mut(&mut self.completed);
            return Arc::make_mut(&mut chunks[index / N]).get_mut(index % N);
        }
        Arc::make_mut(&mut self.tail).get_mut(index % N)
    }
    #[cfg(test)]
    pub(crate) fn remove(&mut self, index: usize) {
        let mut records = self.iter().cloned().collect::<Vec<_>>();
        records.remove(index);
        *self = Self::default();
        for record in records {
            self.push(record);
        }
    }
}

impl<T, const N: usize> std::ops::Index<usize> for ChunkLog<T, N> {
    type Output = T;

    fn index(&self, index: usize) -> &Self::Output {
        if index / N < self.completed.len() {
            &self.completed[index / N][index % N]
        } else {
            &self.tail[index - self.completed.len() * N]
        }
    }
}
