/// Fixed-size ring of samples, oldest first when iterated. Never allocates.
#[derive(Clone, Debug)]
pub struct History<const N: usize> {
    data: [f32; N],
    head: usize,
}

impl<const N: usize> Default for History<N> {
    fn default() -> Self {
        Self { data: [0.0; N], head: 0 }
    }
}

impl<const N: usize> History<N> {
    pub fn push(&mut self, v: f32) {
        self.data[self.head] = v;
        self.head = (self.head + 1) % N;
    }

    pub fn last(&self) -> f32 {
        self.data[(self.head + N - 1) % N]
    }

    pub fn iter(&self) -> impl Iterator<Item = f32> + '_ {
        (0..N).map(|i| self.data[(self.head + i) % N])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_latest_samples_in_order() {
        let mut h = History::<3>::default();
        for v in 1..=5 {
            h.push(v as f32);
        }
        assert_eq!(h.iter().collect::<Vec<_>>(), [3.0, 4.0, 5.0]);
        assert_eq!(h.last(), 5.0);
    }
}
