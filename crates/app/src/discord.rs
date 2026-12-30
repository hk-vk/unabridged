//! What the app shares on Discord, and signing in to it. How it gets there is
//! the `discord-presence` crate's, which the Android app shares.

pub(crate) use discord_presence::*;

use crate::*;

impl Shell {
    /// Launches Discord OAuth2 PKCE sign-in in the browser.
    pub(crate) fn begin_discord_sign_in(&mut self, cx: &mut Context<Self>) {
        // The tab may have been closed: show the same page again.
        if let Some(url) = pending_login() {
            cx.open_url(&url);
            return;
        }
        // Approved already, and being finished.
        if connection_state() == ConnectionState::SigningIn {
            return;
        }
        match start_pkce_login() {
            Ok(login) => {
                cx.open_url(&login.page);
                cx.notify();
                cx.spawn(async move |this, cx| {
                    let result = cx.background_spawn(async move { login.done.recv() }).await;
                    let _ = this.update(cx, |this, cx| {
                        if matches!(result, Ok(Ok(_))) {
                            this.prefs.discord.enabled = true;
                            this.save_prefs(cx);
                            this.discord.invalidate();
                            this.sync_discord();
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            Err(err) => {
                set_last_error(Some(err.to_string()));
                cx.notify();
            }
        }
    }

    /// Signs out of Discord and stops sharing. Left on, sharing would carry on
    /// through Discord Desktop right after pressing Disconnect.
    pub(crate) fn disconnect_discord_account(&mut self, cx: &mut Context<Self>) {
        self.prefs.discord.enabled = false;
        self.save_prefs(cx);
        disconnect_oauth();
        self.discord.invalidate();
        self.sync_discord();
        cx.notify();
    }

    /// Builds the current book snapshot for Discord Rich Presence & its in-app preview.
    pub(crate) fn discord_snapshot(&self) -> Option<Snapshot> {
        let active = self.player.as_ref()?;
        let (author, marketplace, library_cover) = match &self.account {
            Account::Ready(library) => {
                let item = library.items.iter().find(|item| item.asin == active.asin);
                let author = item.map(|item| item.author_names()).unwrap_or_default();
                let cover = item
                    .and_then(|item| item.product.cover_url(500))
                    .map(ToOwned::to_owned);
                let market = if library.is_own_files() {
                    None
                } else {
                    resolve_marketplace(&library.marketplace)
                };
                (author, market, cover)
            }
            _ => (String::new(), None, None),
        };
        let timeline = active.timeline();
        let chapter = timeline.chapter.as_ref().map(|(_, name)| name.clone());
        let chapter_elapsed = (timeline.position - timeline.start).clamp(0.0, timeline.length());
        let chapter_duration = timeline.length();
        let book_duration = active.player.duration().max(chapter_duration);
        let book_elapsed = active.player.position().clamp(0.0, book_duration);
        let is_local = crate::local::is_local(&active.asin) || crate::abs::is_abs(&active.asin);
        let cover_url = library_cover
            .or_else(|| {
                self.search_results
                    .iter()
                    .find(|p| p.asin == active.asin)
                    .and_then(|p| p.cover_url(500))
                    .map(ToOwned::to_owned)
            })
            .or_else(|| self.cover_urls.get(&active.asin).cloned())
            .filter(|u| u.starts_with("https://") || u.starts_with("http://"));
        let audible_url = if !is_local {
            let domain = marketplace.map_or("com", |m| m.domain());
            Some(format!("https://www.audible.{domain}/pd/{}", active.asin))
        } else {
            None
        };
        Some(Snapshot {
            id: active.asin.to_string(),
            title: active.title.clone(),
            author,
            chapter,
            cover_url,
            audible_url,
            chapter_elapsed,
            chapter_duration,
            book_elapsed,
            book_duration,
            playing: active.player.is_playing(),
            rate: active.player.rate(),
        })
    }

    /// Synchronizes Discord Rich Presence when playback or preferences change.
    pub(crate) fn sync_discord(&mut self) {
        let snapshot = self.discord_snapshot();
        self.discord.sync(snapshot.as_ref(), &self.prefs.discord);
    }
}

fn resolve_marketplace(raw: &str) -> Option<audible::Marketplace> {
    let needle = raw.trim().trim_start_matches('.').to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    audible::Marketplace::ALL.into_iter().find(|m| {
        m.country_code() == needle
            || m.domain() == needle
            || m.display_name().eq_ignore_ascii_case(&needle)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_store_by_its_name_or_code() {
        use audible::Marketplace::{India, UnitedKingdom};
        assert_eq!(resolve_marketplace("India"), Some(India));
        assert_eq!(resolve_marketplace("United Kingdom"), Some(UnitedKingdom));
        assert_eq!(resolve_marketplace("in"), Some(India));
    }
}
