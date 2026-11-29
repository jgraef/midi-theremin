pub mod parts;
pub mod si;

pub trait IteratorExt {
    fn maybe_limit(self, limit: Option<usize>) -> MaybeLimitIter<Self>
    where
        Self: Sized;
}

impl<I> IteratorExt for I
where
    I: Iterator,
{
    fn maybe_limit(self, limit: Option<usize>) -> MaybeLimitIter<Self>
    where
        Self: Sized,
    {
        MaybeLimitIter { inner: self, limit }
    }
}

impl<I> Iterator for MaybeLimitIter<I>
where
    I: Iterator,
{
    type Item = I::Item;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(limit) = &mut self.limit {
            if *limit == 0 {
                return None;
            }

            *limit -= 1;
        }

        self.inner.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let (mut lower, mut upper) = self.inner.size_hint();

        if let Some(limit) = self.limit {
            lower = lower.min(limit);

            if let Some(upper) = &mut upper {
                *upper = (*upper).min(limit);
            }
            else {
                upper = Some(limit);
            }
        }

        (lower, upper)
    }
}

impl<I> ExactSizeIterator for MaybeLimitIter<I> where I: ExactSizeIterator {}

#[derive(Clone, Debug)]
pub struct MaybeLimitIter<I> {
    inner: I,
    limit: Option<usize>,
}
