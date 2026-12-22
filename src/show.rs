//! Slideshow order, and which image goes to which display. No I/O.

use crate::model::{Fit, Id, Show, Source, Target, Vault};
use crate::platform::Monitor;
use std::collections::HashSet;

const HISTORY: usize = 50;

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed | 1)
    }
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 16) % n as u64) as usize
    }
    fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1));
        }
    }
}

/// Images the source currently refers to. Folders are live: new images join a running show.
pub fn pool(v: &Vault, source: &Source) -> Vec<Id> {
    match source {
        Source::All => v.images().map(|i| i.id.clone()).collect(),
        Source::Favorites => v.images().filter(|i| i.fav).map(|i| i.id.clone()).collect(),
        Source::Folder(id) => v.folder(id).map_or(vec![], |f| f.items.iter().map(|i| i.id.clone()).collect()),
        Source::Picked(ids) => {
            let have: HashSet<&str> = v.images().map(|i| i.id.as_str()).collect();
            ids.iter().filter(|i| have.contains(i.as_str())).cloned().collect()
        }
    }
}

/// Picks the next `n` images. Shuffle shows every image once before any repeats.
pub fn advance(show: &mut Show, pool: &[Id], n: usize, rng: &mut Rng) -> Vec<Id> {
    if pool.is_empty() {
        return vec![];
    }
    let last = show.history.last().cloned().unwrap_or_default();
    let mut picks: Vec<Id> = vec![];
    if show.shuffle {
        let live: HashSet<&Id> = pool.iter().collect();
        show.bag.retain(|i| live.contains(i));
        while picks.len() < n {
            if show.bag.is_empty() {
                show.bag = pool.to_vec();
                rng.shuffle(&mut show.bag);
            }
            // Avoid the same image on two displays, or twice in a row, when there is a choice.
            let at = (show.bag.iter().rposition(|i| !picks.contains(i) && !last.contains(i)))
                .or_else(|| show.bag.iter().rposition(|i| !picks.contains(i)));
            let at = match at {
                Some(at) => at,
                None if picks.len() < pool.len() => {
                    show.bag.clear();
                    continue;
                }
                None => show.bag.len() - 1,
            };
            picks.push(show.bag.remove(at));
        }
    } else {
        let start = last.last().and_then(|l| pool.iter().position(|i| i == l)).map_or(0, |p| p + 1);
        picks.extend((0..n).map(|k| pool[(start + k) % pool.len()].clone()));
    }
    show.history.push(picks.clone());
    if show.history.len() > HISTORY {
        show.history.remove(0);
    }
    picks
}

/// Steps back to what was shown before, skipping anything deleted since.
pub fn back(show: &mut Show, v_has: impl Fn(&str) -> bool) -> Option<Vec<Id>> {
    show.history.pop()?;
    while let Some(prev) = show.history.last_mut() {
        prev.retain(|i| v_has(i));
        if !prev.is_empty() {
            return Some(prev.clone());
        }
        show.history.pop();
    }
    None
}

/// The target that really applies: a display that is unplugged falls back to all.
pub fn effective(target: &Target, mons: &[Monitor]) -> Target {
    match target {
        Target::One(id) if mons.iter().any(|m| m.id == *id) => target.clone(),
        Target::Each if mons.len() > 1 => Target::Each,
        _ => Target::All,
    }
}

/// How many different images one change needs.
pub fn wanted(target: &Target, fit: Fit, mons: &[Monitor]) -> usize {
    if fit != Fit::Span && effective(target, mons) == Target::Each { mons.len() } else { 1 }
}

/// Pairs displays with images. `None` means every display.
pub fn plan(target: &Target, fit: Fit, mons: &[Monitor], ids: &[Id]) -> Vec<(Option<String>, Id)> {
    let Some(first) = ids.first() else { return vec![] };
    if fit == Fit::Span {
        return vec![(None, first.clone())];
    }
    match effective(target, mons) {
        Target::Each => mons.iter().enumerate().map(|(i, m)| (Some(m.id.clone()), ids[i % ids.len()].clone())).collect(),
        Target::One(id) => vec![(Some(id), first.clone())],
        Target::All => vec![(None, first.clone())],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::sample;

    fn ids(n: usize) -> Vec<Id> {
        (0..n).map(|i| i.to_string()).collect()
    }
    fn mons(n: usize) -> Vec<Monitor> {
        (0..n).map(|i| Monitor { id: format!("m{i}"), x: 0, y: 0, w: 1920, h: 1080 }).collect()
    }

    #[test]
    fn shuffle_shows_everything_before_repeating() {
        for seed in 1..60 {
            let (mut s, p, mut r) = (Show::default(), ids(7), Rng::new(seed * 7919));
            let mut prev = String::new();
            for _ in 0..5 {
                let mut seen = HashSet::new();
                for _ in 0..7 {
                    let x = advance(&mut s, &p, 1, &mut r).remove(0);
                    assert_ne!(x, prev, "same image twice in a row");
                    prev = x.clone();
                    seen.insert(x);
                }
                assert_eq!(seen.len(), 7);
            }
        }
    }

    #[test]
    fn displays_get_distinct_images_when_possible() {
        for seed in 1..60 {
            let (mut s, mut r) = (Show::default(), Rng::new(seed * 104729));
            for _ in 0..30 {
                let got: HashSet<_> = advance(&mut s, &ids(4), 3, &mut r).into_iter().collect();
                assert_eq!(got.len(), 3);
            }
        }
        let mut s = Show::default();
        assert_eq!(advance(&mut s, &ids(1), 3, &mut Rng::new(5)).len(), 3);
        assert!(advance(&mut s, &[], 3, &mut Rng::new(5)).is_empty());
    }

    #[test]
    fn in_order_continues_and_wraps() {
        let mut s = Show { shuffle: false, ..Default::default() };
        let mut r = Rng::new(1);
        assert_eq!(advance(&mut s, &ids(3), 2, &mut r), ["0", "1"]);
        assert_eq!(advance(&mut s, &ids(3), 2, &mut r), ["2", "0"]);
    }

    #[test]
    fn back_skips_deleted() {
        let mut s = Show { shuffle: false, ..Default::default() };
        let mut r = Rng::new(1);
        for _ in 0..3 {
            advance(&mut s, &ids(3), 1, &mut r);
        }
        assert_eq!(back(&mut s, |i| i != "1").unwrap(), ["0"]);
        assert!(back(&mut s, |_| true).is_none());
    }

    #[test]
    fn pool_follows_the_library() {
        let mut v = sample();
        let src = Source::Folder(v.folders[0].id.clone());
        assert_eq!(pool(&v, &src).len(), 3);
        v.folders[0].items.remove(0);
        assert_eq!(pool(&v, &src), ["b", "c"]);
        assert_eq!(pool(&v, &Source::Picked(vec!["a".into(), "d".into()])), ["d"]);
        assert!(pool(&v, &Source::Favorites).is_empty());
    }

    #[test]
    fn plan_covers_targets() {
        let p = |t: Target, f, n| plan(&t, f, &mons(n), &ids(2));
        assert_eq!(p(Target::All, Fit::Fill, 2), [(None, "0".into())]);
        assert_eq!(p(Target::Each, Fit::Fill, 3).iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["0", "1", "0"]);
        assert_eq!(p(Target::Each, Fit::Fill, 1), [(None, "0".into())]);
        assert_eq!(p(Target::One("m1".into()), Fit::Fill, 2), [(Some("m1".into()), "0".into())]);
        assert_eq!(p(Target::One("gone".into()), Fit::Fill, 2), [(None, "0".into())]);
        assert_eq!(p(Target::Each, Fit::Span, 3), [(None, "0".into())]);
        assert_eq!(wanted(&Target::Each, Fit::Span, &mons(3)), 1);
    }
}
