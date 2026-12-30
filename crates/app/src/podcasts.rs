//! The podcast page's episodes: which are listed, and loading more of them.
use crate::backend::{EpisodeCursor, EpisodeOrder};
use crate::*;

/// The episodes listed for the podcast last opened. The episodes themselves
/// are in the library, so their progress follows the player.
pub(crate) struct PodcastPage {
    pub(crate) podcast: audible::Asin,
    /// In the order shown.
    pub(crate) episodes: Vec<audible::Asin>,
    /// How many the podcast has, once known.
    pub(crate) total: Option<usize>,
    pub(crate) oldest_first: bool,
    /// Where the rest start.
    next: Option<EpisodeCursor>,
    pub(crate) loading: bool,
    pub(crate) error: Option<String>,
    /// Counts reloads, so an answer to an earlier one is dropped.
    load: u64,
    /// Set when opening a different podcast so the episode search box clears on next render.
    pub(crate) clear_search: bool,
}

impl PodcastPage {
    pub(crate) fn has_more(&self) -> bool {
        self.next.is_some()
    }
}

/// Whether `item` is a podcast whose episodes are played one by one, rather
/// than something with audio of its own.
pub(crate) fn has_episodes(item: &audible::models::LibraryItem) -> bool {
    item.content_delivery_type.as_deref() == Some("PodcastParent")
}

impl Shell {
    /// Lists `podcast`'s episodes, keeping the ones shown when it is the
    /// podcast last opened.
    pub(crate) fn open_podcast(&mut self, podcast: audible::Asin, cx: &mut Context<Self>) {
        if self.podcast.as_ref().is_none_or(|p| p.podcast != podcast) {
            self.podcast = Some(PodcastPage {
                podcast,
                episodes: Vec::new(),
                total: None,
                oldest_first: false,
                next: None,
                loading: false,
                error: None,
                load: 0,
                clear_search: true,
            });
        }
        self.reload_episodes(cx);
    }

    pub(crate) fn set_oldest_first(&mut self, oldest_first: bool, cx: &mut Context<Self>) {
        if let Some(page) = &mut self.podcast {
            page.oldest_first = oldest_first;
            page.episodes.clear();
        }
        self.reload_episodes(cx);
    }

    pub(crate) fn reload_episodes(&mut self, cx: &mut Context<Self>) {
        if let Some(page) = &mut self.podcast {
            page.load += 1;
            page.next = None;
        }
        self.fetch_episodes(None, cx);
    }

    /// Lists the next episodes, unless they are on their way.
    pub(crate) fn load_more_episodes(&mut self, cx: &mut Context<Self>) {
        let next = self
            .podcast
            .as_ref()
            .filter(|page| !page.loading && page.error.is_none())
            .and_then(|page| page.next);
        if next.is_some() {
            self.fetch_episodes(next, cx);
        }
    }

    /// Tries again after an error, from where it stopped.
    pub(crate) fn retry_episodes(&mut self, cx: &mut Context<Self>) {
        let Some(page) = &mut self.podcast else {
            return;
        };
        if page.loading {
            return;
        }
        let next = page.next;
        if next.is_none() {
            page.load += 1;
        }
        self.fetch_episodes(next, cx);
    }

    fn fetch_episodes(&mut self, after: Option<EpisodeCursor>, cx: &mut Context<Self>) {
        let (Account::Ready(library), Some(page)) = (&self.account, &mut self.podcast) else {
            return;
        };
        let Some(podcast) = library.find(&page.podcast).cloned() else {
            return;
        };
        page.loading = true;
        page.error = None;
        let load = page.load;
        let order = if page.oldest_first {
            EpisodeOrder::OldestFirst
        } else {
            EpisodeOrder::NewestFirst
        };
        let key = library.account_key.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn({
                    let podcast = podcast.clone();
                    async move { backend::episodes(&key, &podcast, order, after) }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let (Account::Ready(library), Some(page)) = (&mut this.account, &mut this.podcast)
                else {
                    return;
                };
                if page.podcast != podcast.asin || page.load != load {
                    return;
                }
                page.loading = false;
                match result {
                    Ok(found) => {
                        if after.is_none() {
                            page.episodes.clear();
                        }
                        page.total = Some(found.total);
                        page.next = found.next;
                        for (asin, ts) in &found.listened {
                            let entry = library.listened.entry(asin.clone()).or_default();
                            *entry = (*entry).max(*ts);
                        }
                        let mut active_episodes = Vec::new();
                        let mut active_listened = Vec::new();
                        for item in found.items {
                            // One released meanwhile moves the pages along.
                            if !page.episodes.contains(&item.asin) {
                                page.episodes.push(item.asin.clone());
                            }
                            // The one in the player knows its place best.
                            let playing = this.player.as_ref().is_some_and(|p| p.asin == item.asin);
                            let keep_existing =
                                playing && library.episodes.contains_key(&item.asin);
                            if !keep_existing {
                                if !crate::abs::is_abs(&item.asin)
                                    && book_progress(&item).unwrap_or(0.) > 0.
                                    && !book_finished(&item)
                                {
                                    if let Some(&ts) = found.listened.get(item.asin.as_str()) {
                                        active_listened.push((item.asin.to_string(), ts));
                                    }
                                    active_episodes.push(item.clone());
                                }
                                library.episodes.insert(item.asin.clone(), item);
                            }
                        }
                        if !active_episodes.is_empty() {
                            let key = library.account_key.clone();
                            cx.background_spawn(async move {
                                let _ =
                                    backend::keep_episodes(&key, active_episodes, active_listened);
                            })
                            .detach();
                        }
                        this.index_covers(cx);
                    }
                    Err(error) => {
                        page.error = Some(error.to_string());
                        // The ones played or downloaded before still play.
                        if page.episodes.is_empty() {
                            let mut known: Vec<_> = library
                                .episodes
                                .values()
                                .filter(|item| {
                                    item.parent_asin.as_deref() == Some(page.podcast.as_str())
                                })
                                .collect();
                            known
                                .sort_by_key(|item| (item.release_date.clone(), item.asin.clone()));
                            if !page.oldest_first {
                                known.reverse();
                            }
                            page.episodes = known.iter().map(|item| item.asin.clone()).collect();
                        }
                    }
                }
                if this.searching_episodes(cx) {
                    this.load_more_episodes(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Whether something is typed in the episode search on the currently open
    /// podcast page. Audible can't search one podcast, so every episode is
    /// loaded to look through.
    pub(crate) fn searching_episodes(&self, cx: &gpui_kit::App) -> bool {
        self.page == Page::Book
            && self.podcast.as_ref().is_some_and(|page| {
                !page.clear_search && self.selected_book.as_ref() == Some(&page.podcast)
            })
            && !self.episode_search.read(cx).value().trim().is_empty()
    }

    /// Remembers an episode about to be played, downloaded or marked, and
    /// gives it its podcast's cover.
    pub(crate) fn keep_episode(&mut self, asin: &audible::Asin, cx: &mut Context<Self>) {
        let Account::Ready(library) = &self.account else {
            return;
        };
        let Some(episode) = library.episodes.get(asin).cloned() else {
            return;
        };
        let podcast = episode
            .parent_asin
            .as_ref()
            .and_then(|parent| audible::Asin::new(parent).ok());
        if let Some(podcast) = podcast {
            if let Some(cover) = self.covers.get(&podcast).cloned() {
                self.covers.insert(asin.clone(), cover);
            }
            if let Some(palette) = self.palettes.get(&podcast).copied() {
                self.palettes.insert(asin.clone(), palette);
            }
        }
        let key = library.account_key.clone();
        let listened = library
            .listened
            .get(asin.as_str())
            .copied()
            .map(|ts| vec![(asin.to_string(), ts)])
            .unwrap_or_default();
        cx.background_spawn(async move {
            if let Err(error) = backend::keep_episodes(&key, vec![episode], listened) {
                eprintln!("Could not remember the episode: {error}");
            }
        })
        .detach();
    }
}
