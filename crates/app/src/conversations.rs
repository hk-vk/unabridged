//! Feedback sent from this computer and what the developer answered, kept in
//! `feedback.json` in the app's support folder and nowhere else. The website
//! gives each message a random code; holding it is the only way to read that
//! conversation or write back (see `crate::feedback`).
use crate::feedback::{Answer, Found, Standing};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// How often coming back to the app looks for answers.
pub(crate) const CHECK_EVERY: Duration = Duration::from_secs(5 * 60);
/// The most the website answers about at once; the newest matter most.
const CHECK_AT_MOST: usize = 20;

/// Something the listener sent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Sent {
    /// Milliseconds since 1970.
    at: i64,
    text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Conversation {
    pub(crate) code: String,
    sent: Vec<Sent>,
    #[serde(default)]
    answers: Vec<Answer>,
    /// The developer closed it.
    #[serde(default)]
    done: bool,
    /// The website no longer knows it, so nothing more can be sent.
    #[serde(default)]
    pub(crate) gone: bool,
    /// The newest answer the listener has opened.
    #[serde(default)]
    seen: u64,
}

/// One message as the conversation shows it.
#[derive(Debug, PartialEq)]
pub(crate) struct Line<'a> {
    pub(crate) from_developer: bool,
    pub(crate) at: i64,
    pub(crate) text: &'a str,
}

impl Conversation {
    /// Every message, oldest first. What started it always comes first, even
    /// when this computer's clock is ahead.
    pub(crate) fn lines(&self) -> Vec<Line<'_>> {
        let mut lines: Vec<_> = self
            .sent
            .iter()
            .map(|sent| Line {
                from_developer: false,
                at: sent.at,
                text: &sent.text,
            })
            .chain(self.answers.iter().map(|answer| Line {
                from_developer: true,
                at: answer.at,
                text: &answer.text,
            }))
            .collect();
        if let Some(rest) = lines.get_mut(1..) {
            rest.sort_by_key(|line| line.at);
        }
        lines
    }

    pub(crate) fn status(&self) -> &'static str {
        if self.done {
            "Done"
        } else if self.lines().last().is_some_and(|line| line.from_developer) {
            "Replied"
        } else {
            "Sent"
        }
    }

    pub(crate) fn unread(&self) -> bool {
        self.newest_answer() > self.seen
    }

    fn newest_answer(&self) -> u64 {
        self.answers
            .iter()
            .map(|answer| answer.id)
            .max()
            .unwrap_or(0)
    }
}

/// Every conversation, newest first.
#[derive(Default)]
pub(crate) struct Conversations {
    pub(crate) all: Vec<Conversation>,
    /// Counts what the listener sent, so a check that began before is dropped.
    sends: u64,
    checked: Option<Instant>,
}

impl Conversations {
    pub(crate) fn load() -> Self {
        let all = path()
            .ok()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            all,
            ..Default::default()
        }
    }

    pub(crate) fn save(&self) -> anyhow::Result<()> {
        let target = path()?;
        crate::backend::write_json(&target, &self.all)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    pub(crate) fn find(&self, code: &str) -> Option<&Conversation> {
        self.all.iter().find(|one| one.code == code)
    }

    pub(crate) fn unread(&self) -> usize {
        self.all.iter().filter(|one| one.unread()).count()
    }

    pub(crate) fn started(&mut self, code: String, text: &str, at: i64) {
        self.sends += 1;
        let text = text.trim().to_string();
        self.all.insert(
            0,
            Conversation {
                code,
                sent: vec![Sent { at, text }],
                answers: Vec::new(),
                done: false,
                gone: false,
                seen: 0,
            },
        );
    }

    /// The listener wrote back, which also reopens it.
    pub(crate) fn wrote_back(&mut self, code: &str, text: &str, at: i64) {
        self.sends += 1;
        if let Some(one) = self.all.iter_mut().find(|one| one.code == code) {
            let text = text.trim().to_string();
            one.sent.push(Sent { at, text });
            one.done = false;
        }
    }

    pub(crate) fn mark_seen(&mut self, code: &str) {
        if let Some(one) = self.all.iter_mut().find(|one| one.code == code) {
            one.seen = one.newest_answer();
        }
    }

    /// The codes to ask about, when the last check was at least `every` ago,
    /// and the mark to hand back to [`Self::apply`].
    pub(crate) fn begin_check(&mut self, every: Duration) -> Option<(Vec<String>, u64)> {
        if self.all.is_empty() || self.checked.is_some_and(|at| at.elapsed() < every) {
            return None;
        }
        let codes: Vec<_> = self
            .all
            .iter()
            .filter(|one| !one.gone)
            .take(CHECK_AT_MOST)
            .map(|one| one.code.clone())
            .collect();
        if codes.is_empty() {
            return None;
        }
        self.checked = Some(Instant::now());
        Some((codes, self.sends))
    }

    /// Clears the cooldown after a failed check so returning online retries immediately.
    pub(crate) fn check_failed(&mut self, began: u64) {
        if began == self.sends {
            self.checked = None;
        }
    }

    /// Takes in what a check found. Whether anything changed.
    pub(crate) fn apply(&mut self, found: Vec<Found>, began: u64) -> bool {
        if began != self.sends {
            // Something was sent meanwhile, so this may already be old.
            self.checked = None;
            return false;
        }
        let before = self.all.clone();
        for found in found {
            let Some(one) = self.all.iter_mut().find(|one| one.code == found.code) else {
                continue;
            };
            match found.status {
                Standing::Unavailable => {}
                Standing::Unknown => one.gone = true,
                Standing::Sent | Standing::Replied | Standing::Done => {
                    one.gone = false;
                    one.done = found.status == Standing::Done;
                    one.answers = found.answers;
                }
            }
        }
        self.all != before
    }
}

fn path() -> anyhow::Result<std::path::PathBuf> {
    Ok(crate::paths::support()?.join("feedback.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(status: Standing, answers: &[(u64, i64, &str)]) -> Vec<Found> {
        vec![Found {
            code: "a".into(),
            status,
            answers: answers
                .iter()
                .map(|(id, at, text)| Answer {
                    id: *id,
                    at: *at,
                    text: (*text).into(),
                })
                .collect(),
        }]
    }

    fn check(all: &mut Conversations, found: Vec<Found>) -> bool {
        let (_, began) = all.begin_check(Duration::ZERO).unwrap();
        all.apply(found, began)
    }

    #[test]
    fn an_answer_is_new_until_it_is_opened() {
        let mut all = Conversations::default();
        all.started("a".into(), " Books missing ", 1000);
        assert_eq!((all.all[0].status(), all.unread()), ("Sent", 0));

        assert!(check(
            &mut all,
            found(Standing::Replied, &[(7, 2000, "Fixed")])
        ));
        assert_eq!((all.all[0].status(), all.unread()), ("Replied", 1));
        all.mark_seen("a");
        assert_eq!(all.unread(), 0);
        assert!(!check(
            &mut all,
            found(Standing::Replied, &[(7, 2000, "Fixed")])
        ));

        assert!(check(
            &mut all,
            found(Standing::Done, &[(7, 2000, "Fixed")])
        ));
        assert_eq!((all.all[0].status(), all.unread()), ("Done", 0));
    }

    #[test]
    fn writing_back_reopens_it_and_an_older_check_is_dropped() {
        let mut all = Conversations::default();
        all.started("a".into(), "Books missing", 1000);
        check(&mut all, found(Standing::Done, &[(7, 2000, "Fixed")]));

        let (_, began) = all.begin_check(Duration::ZERO).unwrap();
        all.wrote_back("a", "Still missing", 3000);
        assert!(!all.apply(found(Standing::Done, &[(7, 2000, "Fixed")]), began));
        assert_eq!(all.all[0].status(), "Sent");
        // The dropped one is made up for at once.
        assert!(all.begin_check(CHECK_EVERY).is_some());
        assert!(all.begin_check(CHECK_EVERY).is_none());
    }

    #[test]
    fn what_was_known_stays_when_the_website_cannot_say() {
        let mut all = Conversations::default();
        all.started("a".into(), "Books missing", 1000);
        check(&mut all, found(Standing::Replied, &[(7, 2000, "Fixed")]));
        assert!(!check(&mut all, found(Standing::Unavailable, &[])));
        assert!(check(&mut all, found(Standing::Unknown, &[])));
        assert!(all.all[0].gone);
        assert_eq!(all.all[0].lines().len(), 2);
    }

    #[test]
    fn the_first_message_leads_even_with_a_fast_clock() {
        let mut all = Conversations::default();
        all.started("a".into(), "First", 9000);
        check(&mut all, found(Standing::Replied, &[(7, 2000, "Second")]));
        all.wrote_back("a", "Third", 3000);
        let texts: Vec<_> = all.all[0].lines().iter().map(|line| line.text).collect();
        assert_eq!(texts, ["First", "Second", "Third"]);
    }

    #[test]
    fn they_are_there_after_a_restart() {
        let mut all = Conversations::default();
        all.started("a".into(), "Books missing", 1000);
        check(&mut all, found(Standing::Replied, &[(7, 2000, "Fixed")]));
        let bytes = serde_json::to_vec(&all.all).unwrap();
        let read: Vec<Conversation> = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(read, all.all);
    }
}
