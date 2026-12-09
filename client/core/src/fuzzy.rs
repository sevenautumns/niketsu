use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, Waker};

use anyhow::Result;
use futures::Future;
use fuzzy_matcher::FuzzyMatcher;
use fuzzy_matcher::skim::SkimMatcherV2;
use rayon::prelude::{IntoParallelRefIterator, ParallelIterator};
use rayon::slice::ParallelSliceMut;
use tokio::task::JoinHandle;

use crate::util::FuzzyResult;

/// How many of the entries a search found it gives at most: those that
/// match best. A front end shows what it is given, so both show the same,
/// and one that lays out a row for each stays quick while its user types.
pub const FOUND_AT_MOST: usize = 300;

pub trait FuzzyEntry: Clone + Send + Sync + 'static {
    fn key(&self) -> &str;
}

pub trait FuzzySearchable<E>
where
    E: FuzzyEntry,
{
    fn fuzzy_search(&self, query: String) -> FuzzySearch<E>;
    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug)]
pub struct FuzzySearch<E>
where
    E: FuzzyEntry,
{
    handle: JoinHandle<Vec<FuzzyResult<E>>>,
    stop: Arc<AtomicBool>,
}

impl<E> FuzzySearch<E>
where
    E: FuzzyEntry,
{
    pub fn new<S>(query: String, store: S) -> Self
    where
        S: Send + Sync + 'static + for<'a> IntoParallelRefIterator<'a, Item = &'a E>,
    {
        let stop = Arc::<AtomicBool>::default();
        let handle = Self::search(query, store, stop.clone());

        Self { handle, stop }
    }

    pub fn search<S>(
        query: String,
        store: S,
        stop: Arc<AtomicBool>,
    ) -> JoinHandle<Vec<FuzzyResult<E>>>
    where
        S: Send + Sync + 'static + for<'a> IntoParallelRefIterator<'a, Item = &'a E>,
    {
        tokio::task::spawn_blocking(move || {
            let matcher = SkimMatcherV2::default();
            let mut scores = store
                .par_iter()
                .filter_map(|entry| {
                    if stop.load(Ordering::Relaxed) {
                        return Some(Err(anyhow::anyhow!("search stopped")));
                    }
                    let (score, hits) = matcher.fuzzy_indices(entry.key(), &query)?;
                    Some(Ok(FuzzyResult {
                        score,
                        hits,
                        entry: entry.clone(),
                    }))
                })
                .collect::<Result<Vec<_>>>()
                .unwrap_or_default();
            scores.par_sort_by_key(|r| -r.score);
            scores.truncate(FOUND_AT_MOST);
            scores
        })
    }

    pub fn is_finished(&self) -> bool {
        self.handle.is_finished()
    }

    pub fn poll(&mut self) -> Option<Vec<FuzzyResult<E>>> {
        let mut ctx = Context::from_waker(Waker::noop());
        let poll = Pin::new(&mut self.handle).poll(&mut ctx);
        match poll {
            Poll::Ready(Ok(res)) => Some(res),
            _ => None,
        }
    }

    pub fn abort(self) {
        drop(self)
    }
}

impl<E> Future for FuzzySearch<E>
where
    E: FuzzyEntry,
{
    type Output = Vec<FuzzyResult<E>>;

    fn poll(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Self::Output> {
        let handle = unsafe { self.map_unchecked_mut(|s| &mut s.handle) };
        let poll = handle.poll(cx);
        let Poll::Ready(results) = poll else {
            return Poll::Pending;
        };
        let results = results.unwrap_or_default();
        Poll::Ready(results)
    }
}

impl<E> Drop for FuzzySearch<E>
where
    E: FuzzyEntry,
{
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_database::{FileEntry, FileStore};

    #[tokio::test]
    async fn test_fuzzy_search() {
        let query = String::from("vdo2");

        let entry1 = FileEntry::new(String::from("video1"), "".into(), None);
        let entry2 = FileEntry::new(String::from("video2"), "".into(), None);
        let entry3 = FileEntry::new(String::from("video21"), "".into(), None);
        let entry4 = FileEntry::new(String::from("video12"), "".into(), None);
        let entry5 = FileEntry::new(String::from("video101"), "".into(), None);
        let store = FileStore::from_iter([
            entry1,
            entry2.clone(),
            entry3.clone(),
            entry4.clone(),
            entry5,
        ]);

        let results = FuzzySearch::new(query, store).await;

        assert_eq!(results.len(), 3);
        assert!(results.iter().any(|r| r.entry.eq(&entry2)));
        assert!(results.iter().any(|r| r.entry.eq(&entry3)));
        assert!(results.iter().any(|r| r.entry.eq(&entry4)));
        assert!(results[0].score >= results[1].score);
        assert!(results[1].score >= results[2].score);
    }

    #[tokio::test]
    async fn of_more_than_a_search_gives_the_best_are_left() {
        let more = FOUND_AT_MOST + 50;
        let file = |number: usize| FileEntry::new(format!("video {number:03}"), "".into(), None);
        let store = FileStore::from_iter((0..more).map(file));

        let all = FuzzySearch::new(String::from("video"), store.clone()).await;
        assert_eq!(all.len(), FOUND_AT_MOST);
        // with nothing typed every entry matches as well as the next, and
        // the first of the store are left
        let any = FuzzySearch::new(String::new(), store.clone()).await;
        assert_eq!(any.len(), FOUND_AT_MOST);
        assert_eq!(any[0].entry.file_name(), "video 000");

        // the best match is left wherever it is in the store
        let last = format!("video {:03}", more - 1);
        let best = FuzzySearch::new(last.clone(), store).await;
        assert_eq!(best[0].entry.file_name(), last);
    }
}
