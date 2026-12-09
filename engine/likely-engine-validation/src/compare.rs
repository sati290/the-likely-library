//! Two runs' logits compared position by position (docs/architecture.md#validation): max and mean
//! |Δlogit|, KL divergence, top-1 and top-5 agreement, and where top-1 differs, whether it's a
//! near-tie.

/// log-softmax in f64.
pub fn log_softmax(x: &[f32]) -> Vec<f64> {
    let m = x.iter().fold(f32::NEG_INFINITY, |m, &v| m.max(v)) as f64;
    let s: f64 = x.iter().map(|&v| (v as f64 - m).exp()).sum();
    let ls = s.ln();
    x.iter().map(|&v| v as f64 - m - ls).collect()
}

/// The indices of the `k` largest values (all of them if fewer; at least one), largest first.
pub fn top(x: &[f32], k: usize) -> Vec<usize> {
    let k = k.min(x.len());
    let mut idx: Vec<usize> = (0..x.len()).collect();
    idx.select_nth_unstable_by(k - 1, |&a, &b| x[b].total_cmp(&x[a]));
    idx.truncate(k);
    idx.sort_by(|&a, &b| x[b].total_cmp(&x[a]));
    idx
}

/// A position where the two runs' best tokens differ.
#[derive(Clone, Copy, Debug)]
pub struct Disagreement {
    pub pos: usize,
    /// The reference's gap between its two best logits.
    pub gap: f32,
    /// Max |Δlogit| at that position.
    pub max_delta: f32,
}

impl Disagreement {
    /// The two runs' logits differ there by more than the reference's margin, so either could
    /// come first (docs/research/engine-spike.md#criteria).
    pub fn is_near_tie(&self) -> bool {
        self.gap < self.max_delta
    }
}

/// The comparison so far, over every position [`Stats::add`]ed.
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub n: usize,
    pub max_delta: f32,
    sum_delta: f64,
    kl: f64,
    pub kl_max: f64,
    pub top1: usize,
    pub top5: usize,
    pub disagreements: Vec<Disagreement>,
}

impl Stats {
    /// One position: the reference run's logits and ours.
    pub fn add(&mut self, pos: usize, reference: &[f32], ours: &[f32]) {
        let mut md = 0.0f32;
        let mut sd = 0.0f64;
        for (a, b) in reference.iter().zip(ours) {
            let d = (a - b).abs();
            md = md.max(d);
            sd += d as f64;
        }
        self.max_delta = self.max_delta.max(md);
        self.sum_delta += sd / reference.len() as f64;
        let (p, q) = (log_softmax(reference), log_softmax(ours));
        let kl: f64 = p
            .iter()
            .zip(&q)
            .map(|(&lp, &lq)| lp.exp() * (lp - lq))
            .sum();
        self.kl += kl;
        self.kl_max = self.kl_max.max(kl);
        let (tr, to) = (top(reference, 5), top(ours, 5));
        if tr[0] == to[0] {
            self.top1 += 1;
        } else {
            self.disagreements.push(Disagreement {
                pos,
                gap: reference[tr[0]] - reference[tr[1]],
                max_delta: md,
            });
        }
        if tr == to {
            self.top5 += 1;
        }
        self.n += 1;
    }

    /// Mean over positions of the mean |Δlogit|.
    pub fn mean_delta(&self) -> f64 {
        self.sum_delta / self.n as f64
    }

    /// Mean KL divergence of ours from the reference, in nats.
    pub fn kl_mean(&self) -> f64 {
        self.kl / self.n as f64
    }

    /// Every top-1 difference is a near-tie.
    pub fn only_near_ties(&self) -> bool {
        self.disagreements.iter().all(Disagreement::is_near_tie)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn softmax_and_top() {
        let l = log_softmax(&[0.0, 0.0]);
        assert!((l[0] - 0.5f64.ln()).abs() < 1e-15 && l[0] == l[1]);
        assert_eq!(top(&[1.0, 3.0, 2.0], 2), [1, 2]);
        assert_eq!(top(&[1.0, 3.0], 5), [1, 0]);
    }

    #[test]
    fn stats() {
        let mut s = Stats::default();
        s.add(0, &[1.0, 0.0, 0.0], &[1.0, 0.0, 0.0]);
        assert_eq!((s.top1, s.top5, s.max_delta, s.kl_mean()), (1, 1, 0.0, 0.0));
        // The best token swaps: a gap of 0.1 against a difference of 0.2, a near-tie.
        s.add(1, &[1.1, 1.0, 0.0], &[0.9, 1.1, 0.0]);
        assert_eq!((s.n, s.top1, s.top5), (2, 1, 1));
        assert!((s.max_delta - 0.2).abs() < 1e-6 && s.kl_mean() > 0.0);
        let d = s.disagreements[0];
        assert_eq!(d.pos, 1);
        assert!(d.is_near_tie() && s.only_near_ties());
        // A gap of 1 against a difference of 0.6: not one.
        s.add(2, &[2.0, 1.0, 0.0], &[1.4, 1.6, 0.0]);
        assert!(!s.disagreements[1].is_near_tie() && !s.only_near_ties());
    }
}
