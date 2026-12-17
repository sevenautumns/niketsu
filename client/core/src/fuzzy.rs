use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, Waker};

use anyhow::Result;
use futures::Future;
use fuzzy_matcher::FuzzyMatcher;
use fuzzy_matcher::skim::SkimMatcherV2;
use n0_future::task::JoinHandle;
use rayon::prelude::{IntoParallelRefIterator, ParallelIterator};
use rayon::slice::ParallelSliceMut;

use crate::ui::LISTED_AT_MOST;
use crate::util::FuzzyResult;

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

/// Does `work` where it holds up nothing else: on a thread of tokio's for
/// work that blocks. A page in a browser has no thread but its own, which
/// does it when it gets to it.
fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> JoinHandle<T> {
    #[cfg(not(target_arch = "wasm32"))]
    return tokio::task::spawn_blocking(work);
    #[cfg(target_arch = "wasm32")]
    n0_future::task::spawn(async { work() })
}

/// The entries that fit `query` best, best first, as many as a front end
/// shows: a search that answers at once, for a list short enough to be
/// searched while a key is pressed. Entries that fit as well as each other
/// keep their order, so with nothing typed the first entries are left. The
/// case of a letter does not count.
pub fn best<E: FuzzyEntry>(
    entries: impl IntoIterator<Item = E>,
    query: &str,
) -> Vec<FuzzyResult<E>> {
    let matcher = SkimMatcherV2::default().ignore_case();
    let mut found: Vec<_> = entries
        .into_iter()
        .filter_map(|entry| {
            let (score, hits) = matcher.fuzzy_indices(entry.key(), query)?;
            Some(FuzzyResult { score, hits, entry })
        })
        .collect();
    found.sort_by_key(|result| std::cmp::Reverse(result.score));
    found.truncate(LISTED_AT_MOST);
    found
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
        aside(move || {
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
            // those that match best, as many as a front end shows
            scores.truncate(LISTED_AT_MOST);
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
    use std::path::PathBuf;

    use super::*;
    use crate::file_database::{FileEntry, FileStore};

    #[tokio::test]
    async fn test_fuzzy_search() {
        let query = String::from("vdo2");

        let entry1 = FileEntry::new(String::from("video1"), PathBuf::new(), None);
        let entry2 = FileEntry::new(String::from("video2"), PathBuf::new(), None);
        let entry3 = FileEntry::new(String::from("video21"), PathBuf::new(), None);
        let entry4 = FileEntry::new(String::from("video12"), PathBuf::new(), None);
        let entry5 = FileEntry::new(String::from("video101"), PathBuf::new(), None);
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
        let more = LISTED_AT_MOST + 50;
        let file =
            |number: usize| FileEntry::new(format!("video {number:04}"), PathBuf::new(), None);
        let store = FileStore::from_iter((0..more).map(file));

        let all = FuzzySearch::new(String::from("video"), store.clone()).await;
        assert_eq!(all.len(), LISTED_AT_MOST);
        // with nothing typed every entry matches as well as the next, and
        // the first of the store are left
        let any = FuzzySearch::new(String::new(), store.clone()).await;
        assert_eq!(any.len(), LISTED_AT_MOST);
        assert_eq!(any[0].entry.file_name(), "video 0000");

        // the best match is left wherever it is in the store
        let last = format!("video {:04}", more - 1);
        let best = FuzzySearch::new(last.clone(), store).await;
        assert_eq!(best[0].entry.file_name(), last);
    }

    #[test]
    fn the_best_fit_comes_first_and_the_rest_keep_their_order() {
        let entry = |name: &str| FileEntry::new(name.to_string(), PathBuf::new(), None);
        let names = ["video1", "video2", "video21", "video12", "video101"];
        let found = |query: &str| -> Vec<String> {
            let found = best(names.map(entry), query);
            found
                .iter()
                .map(|r| r.entry.file_name().to_string())
                .collect()
        };
        assert_eq!(found("")[..], names.map(String::from)[..]);
        assert_eq!(found("video2")[0], "video2");
        assert_eq!(found("vdo2").len(), 3);
        assert_eq!(found("x"), Vec::<String>::new());
        // in any case, and the characters that fit are counted
        let hits = best([entry("Harbour Lights")], "hl");
        assert_eq!(hits[0].hits, [0, 8]);
        assert_eq!(best([entry("Harbour Lights")], "HARB").len(), 1);
    }

    #[test]
    fn the_best_are_as_many_as_a_front_end_shows() {
        let file =
            |number: usize| FileEntry::new(format!("video {number:04}"), PathBuf::new(), None);
        let all = best((0..LISTED_AT_MOST + 5).map(file), "video");
        assert_eq!(all.len(), LISTED_AT_MOST);
    }
}
