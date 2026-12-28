//! Watched-set state machine for the one-shot follower.
//!
//! Pure logic only — no I/O, no UI. `follow.rs` polls the app and feeds the
//! results in here; the interactive screen may reuse [`classify_item`] the
//! same way.
//!
//! ## Concepts
//!
//! - [`ItemStatus`] is the per-item rendering/outcome view of one queue item
//!   (see [`classify_item`]). `paused` is deliberately *not* terminal.
//! - A [`WatchedSet`] tracks every item belonging to one `add` call: the
//!   placeholder item first returned by `status(id)`, and — when a playlist
//!   placeholder is expanded by the app (the placeholder id is deleted and
//!   children are inserted copying its `batchId`) — the children found via
//!   `list` with that `batchId`. Any other tracked id that disappears is
//!   `removed`.
//! - [`classify_duplicate`] implements the duplicate rule for an `add`
//!   result with status `duplicate` (which has no id): look the URL up in
//!   `list`; unfinished matches are followed by id, a completed match is
//!   "already downloaded: <path>", and no match at all is "already
//!   downloaded".
//! - [`initial_from_status`] handles the very first `status(id)` read after
//!   an `add`: present -> start watching; already gone -> the playlist was
//!   added (the follower reports it and stops watching that URL).
//!
//! ## Public API used by `follow.rs`
//!
//! - `ItemStatus`, `classify_item`, `is_terminal`, `Outcome`, `outcome_of`
//! - `DuplicateOutcome`, `classify_duplicate`
//! - `WatchedSet` (`new`, `from_item`, `observe`, `observe_list`,
//!   `handle_disappearance`, `mark_removed`, `ids`, `items`,
//!   `is_empty`, `batch_id`, `all_terminal`, `overall_outcome`,
//!   `status_of`)
//! - `InitialObservation`, `initial_from_status`
//! - helpers `item_id`, `item_batch_id`, `extract_items`, `extract_item`

use std::collections::BTreeMap;

use serde_json::Value;

use crate::error::EXIT_FAILED;
use crate::text::{item_eta, item_speed, sanitize};

/// Rendering/outcome view of a single queue item.
#[derive(Debug, Clone, PartialEq)]
pub enum ItemStatus {
    /// `queued` / `scheduled` (and anything unrecognised).
    Waiting,
    /// `expanding`.
    ReadingPlaylist,
    /// `downloading`.
    Downloading {
        progress: f64,
        speed: String,
        eta: String,
        downloaded: u64,
        total: u64,
    },
    /// `paused` — shown, but never terminal.
    Paused { progress: f64 },
    /// `completed`.
    Done { path: String },
    /// `error`.
    Failed { error: String },
    /// `canceled`.
    Canceled,
    /// The item disappeared from the queue without being replaced.
    Removed,
    /// Synthesised for an add whose placeholder was already gone on the
    /// first read (playlist expansion finished instantly).
    #[allow(dead_code)]
    PlaylistAdded,
}

impl ItemStatus {
    pub fn is_terminal(&self) -> bool {
        is_terminal(self)
    }
}

/// Terminal states are `completed`, `error`, `canceled` and removed (plus
/// the synthesised playlist-added outcome). `paused` is not terminal.
pub fn is_terminal(status: &ItemStatus) -> bool {
    matches!(
        status,
        ItemStatus::Done { .. }
            | ItemStatus::Failed { .. }
            | ItemStatus::Canceled
            | ItemStatus::Removed
            | ItemStatus::PlaylistAdded
    )
}

/// Classifies one raw queue item. All remote text (path, error) is
/// sanitized here so renderers can print fields directly.
pub fn classify_item(item: &Value) -> ItemStatus {
    let raw_status = item.get("status").and_then(Value::as_str).unwrap_or("");
    match raw_status {
        "expanding" => ItemStatus::ReadingPlaylist,
        "downloading" => ItemStatus::Downloading {
            progress: progress_of(item),
            speed: item_speed(item),
            eta: item_eta(item),
            downloaded: item
                .get("downloadedBytes")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            total: item.get("totalBytes").and_then(Value::as_u64).unwrap_or(0),
        },
        "paused" => ItemStatus::Paused {
            progress: progress_of(item),
        },
        "completed" => ItemStatus::Done {
            path: string_field(item, "filePath"),
        },
        "error" => ItemStatus::Failed {
            error: string_field(item, "error"),
        },
        "canceled" => ItemStatus::Canceled,
        // "queued", "scheduled", missing and unknown statuses: keep waiting
        // rather than ending the follow early on something unexpected.
        _ => ItemStatus::Waiting,
    }
}

/// Overall outcome of one followed URL (or of one item): drives exit code 1
/// when anything failed, was canceled, was removed or was invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Success,
    Failed,
    Canceled,
    Removed,
    Invalid,
}

impl Outcome {
    pub fn is_failure(&self) -> bool {
        !matches!(self, Outcome::Success)
    }

    #[allow(dead_code)]
    pub fn exit_code(&self) -> i32 {
        if self.is_failure() {
            EXIT_FAILED
        } else {
            0
        }
    }
}

/// The outcome for a single item status, or `None` while it is unfinished.
pub fn outcome_of(status: &ItemStatus) -> Option<Outcome> {
    match status {
        ItemStatus::Done { .. } | ItemStatus::PlaylistAdded => Some(Outcome::Success),
        ItemStatus::Failed { .. } => Some(Outcome::Failed),
        ItemStatus::Canceled => Some(Outcome::Canceled),
        ItemStatus::Removed => Some(Outcome::Removed),
        ItemStatus::Waiting
        | ItemStatus::ReadingPlaylist
        | ItemStatus::Downloading { .. }
        | ItemStatus::Paused { .. } => None,
    }
}

fn progress_of(item: &Value) -> f64 {
    for key in ["progress", "percent"] {
        if let Some(value) = item.get(key).and_then(Value::as_f64) {
            if value.is_finite() {
                return value.clamp(0.0, 100.0);
            }
        }
    }
    0.0
}

fn string_field(item: &Value, key: &str) -> String {
    match item.get(key).and_then(Value::as_str) {
        Some(text) => sanitize(text).trim().to_string(),
        None => String::new(),
    }
}

pub fn item_id(item: &Value) -> Option<i64> {
    item.get("id").and_then(Value::as_i64)
}

pub fn item_batch_id(item: &Value) -> Option<String> {
    item.get("batchId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|batch| !batch.is_empty())
        .map(str::to_string)
}

/// Extracts the `items` array from a `list` result (`{"items":[...]}`), or
/// from a bare array result. Returns owned clones.
pub fn extract_items(result: &Value) -> Vec<Value> {
    if let Some(items) = result.get("items").and_then(Value::as_array) {
        return items.clone();
    }
    if let Some(items) = result.as_array() {
        return items.clone();
    }
    Vec::new()
}

/// Extracts the `item` from a `status` result (`{"item":{...}}`); `None`
/// when the item is missing or explicitly null (the app's way of saying
/// "that id is gone").
pub fn extract_item(result: &Value) -> Option<Value> {
    match result.get("item") {
        Some(Value::Null) | None => None,
        Some(item) => Some(item.clone()),
    }
}

// ---------------------------------------------------------------------------
// Duplicates
// ---------------------------------------------------------------------------

/// What to do with a `duplicate` add result.
#[derive(Debug, Clone, PartialEq)]
pub enum DuplicateOutcome {
    /// Unfinished matches: follow these item ids (their snapshots are in
    /// the `list` the caller already fetched).
    Follow(Vec<i64>),
    /// A completed match: "already downloaded: <path>" (`path` may be empty
    /// if the item carries no filePath).
    Completed { path: String },
    /// No queue item with that URL at all: plain "already downloaded".
    AlreadyDownloaded,
}

/// Classifies a duplicate against a `list` snapshot: items whose `url`
/// equals the add result's `url` exactly. Unfinished (non-completed)
/// matches win and are followed; otherwise a completed match yields its
/// path; no matches means the URL is only in history.
pub fn classify_duplicate(items: &[Value], url: &str) -> DuplicateOutcome {
    let mut unfinished: Vec<i64> = Vec::new();
    let mut completed_path: Option<String> = None;
    for item in items {
        if item.get("url").and_then(Value::as_str) != Some(url) {
            continue;
        }
        let status = classify_item(item);
        match &status {
            ItemStatus::Done { path } => {
                let replace = completed_path
                    .as_deref()
                    .map_or(true, |existing| existing.is_empty() && !path.is_empty());
                if replace {
                    completed_path = Some(path.clone());
                }
            }
            ItemStatus::Canceled => {
                // The app never reports a canceled row as an HTTP duplicate,
                // but if one shows up in `list` it is neither actionable
                // work nor a completed download: skip it.
            }
            _ => {
                if let Some(id) = item_id(item) {
                    unfinished.push(id);
                }
            }
        }
    }
    if !unfinished.is_empty() {
        return DuplicateOutcome::Follow(unfinished);
    }
    match completed_path {
        Some(path) => DuplicateOutcome::Completed { path },
        None => DuplicateOutcome::AlreadyDownloaded,
    }
}

// ---------------------------------------------------------------------------
// First status read after an add
// ---------------------------------------------------------------------------

/// Result of the first `status(id)` read for a freshly added item.
#[derive(Debug, Clone, PartialEq)]
pub enum InitialObservation {
    /// The item exists: watch it (and its batch).
    Tracked(WatchedSet),
    /// The id is already gone: the playlist expansion finished before we
    /// could read the placeholder. Report "playlist added" and stop
    /// watching this URL.
    PlaylistAdded,
}

/// Builds the watched set from the first `status` result. `status_item` is
/// `extract_item(result)` — `None` covers both `{item: null}` and an RPC
/// "not found" error, which the caller also maps to `None`.
pub fn initial_from_status(placeholder_id: i64, status_item: Option<&Value>) -> InitialObservation {
    match status_item {
        Some(item) => InitialObservation::Tracked(WatchedSet::from_item(item, placeholder_id)),
        None => InitialObservation::PlaylistAdded,
    }
}

// ---------------------------------------------------------------------------
// Watched set
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
struct TrackedItem {
    /// Latest snapshot seen for this id (kept so a removed item still has
    /// its name for the final line, and so an expanding placeholder is
    /// recognisable when it vanishes).
    item: Value,
    removed: bool,
    /// Set when an `expanding` placeholder vanished but no children were in
    /// the list yet: give expansion one more poll to deliver children
    /// before declaring the placeholder removed.
    pending_expansion: bool,
    ever_expanding: bool,
}

impl TrackedItem {
    fn status(&self) -> ItemStatus {
        if self.removed {
            ItemStatus::Removed
        } else {
            classify_item(&self.item)
        }
    }
}

/// The set of items belonging to one `add` call, in first-seen order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WatchedSet {
    batch_id: Option<String>,
    placeholder_id: Option<i64>,
    order: Vec<i64>,
    items: BTreeMap<i64, TrackedItem>,
}

/// What happened when a tracked id could not be read any more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Disappearance {
    /// A placeholder was replaced by children with the same `batchId`;
    /// those children are now tracked and the placeholder is dropped
    /// (not an outcome failure — playlist expansion is success).
    Expanded { new_ids: Vec<i64> },
    /// An expanding placeholder vanished with no children in this list
    /// yet. Not terminal: poll once more, then it becomes `Removed`.
    PendingExpansion,
    /// The id is gone for good: terminal `removed`.
    Removed,
}

impl WatchedSet {
    /// An empty set, optionally seeded with the batch/placeholder ids that
    /// are known before the first item snapshot arrives.
    pub fn new(batch_id: Option<String>, placeholder_id: Option<i64>) -> Self {
        WatchedSet {
            batch_id,
            placeholder_id,
            order: Vec::new(),
            items: BTreeMap::new(),
        }
    }

    /// A set tracking exactly this item (adopting its `batchId` if any).
    pub fn from_item(item: &Value, placeholder_id: i64) -> Self {
        let mut set = WatchedSet::new(item_batch_id(item), Some(placeholder_id));
        set.observe(item);
        if set.batch_id.is_none() {
            set.batch_id = item_batch_id(item);
        }
        set
    }

    #[allow(dead_code)]
    pub fn batch_id(&self) -> Option<&str> {
        self.batch_id.as_deref()
    }

    #[allow(dead_code)]
    pub fn placeholder_id(&self) -> Option<i64> {
        self.placeholder_id
    }

    /// Tracked ids in first-seen order.
    pub fn ids(&self) -> Vec<i64> {
        self.order.clone()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Latest snapshots in first-seen order.
    pub fn items(&self) -> Vec<Value> {
        self.order
            .iter()
            .filter_map(|id| self.items.get(id).map(|tracked| tracked.item.clone()))
            .collect()
    }

    /// Current classified status of one tracked id.
    pub fn status_of(&self, id: i64) -> Option<ItemStatus> {
        self.items.get(&id).map(TrackedItem::status)
    }

    /// Records/updates one item snapshot by id. Adopts its `batchId` when
    /// the set does not have one yet. Items without a numeric id are
    /// ignored.
    pub fn observe(&mut self, item: &Value) {
        let Some(id) = item_id(item) else {
            return;
        };
        if self.batch_id.is_none() {
            self.batch_id = item_batch_id(item);
        }
        let ever_expanding = matches!(classify_item(item), ItemStatus::ReadingPlaylist);
        match self.items.get_mut(&id) {
            Some(tracked) => {
                tracked.item = item.clone();
                tracked.removed = false;
                if ever_expanding {
                    tracked.ever_expanding = true;
                }
            }
            None => {
                self.order.push(id);
                self.items.insert(
                    id,
                    TrackedItem {
                        item: item.clone(),
                        removed: false,
                        pending_expansion: false,
                        ever_expanding,
                    },
                );
            }
        }
    }

    /// Records every list item that belongs to this set — already-tracked
    /// ids, plus (when the batch is known) any item carrying the same
    /// `batchId`. Returns the ids that were not tracked before this call
    /// (playlist children picked up after a placeholder vanished).
    pub fn observe_list(&mut self, items: &[Value]) -> Vec<i64> {
        let mut added = Vec::new();
        for item in items {
            let Some(id) = item_id(item) else {
                continue;
            };
            let already = self.items.contains_key(&id);
            let belongs = already
                || match (&self.batch_id, item_batch_id(item)) {
                    (Some(batch), Some(item_batch)) => batch == &item_batch,
                    _ => false,
                };
            if !belongs {
                continue;
            }
            self.observe(item);
            if !already {
                added.push(id);
            }
        }
        added
    }

    /// Pure disappearance handling against a `list` snapshot: first pick up
    /// any children carrying this batch (a placeholder replaced by them is
    /// expansion, not removal), then decide. The caller passes the list it
    /// just fetched; `handle_disappearance` performs no I/O itself.
    pub fn handle_disappearance(&mut self, id: i64, list_items: &[Value]) -> Disappearance {
        let new_ids: Vec<i64> = self
            .observe_list(list_items)
            .into_iter()
            .filter(|new_id| *new_id != id)
            .collect();

        let Some(tracked) = self.items.get(&id) else {
            // Not tracked (e.g. duplicate cleanup): nothing to decide.
            return Disappearance::Removed;
        };

        if !new_ids.is_empty() {
            // Placeholder replaced by children with the same batchId.
            self.drop_id(id);
            return Disappearance::Expanded { new_ids };
        }

        if tracked.ever_expanding && !tracked.pending_expansion {
            // An expanding placeholder vanished but the children are not in
            // this snapshot yet — expansion may still be landing. Give it
            // one more poll (the follower stays in the loop because this
            // item still reports ReadingPlaylist, so the follower keeps
            // polling; a second disappearance with still no children
            // falls through to `Removed` below.
            if let Some(tracked) = self.items.get_mut(&id) {
                tracked.pending_expansion = true;
            }
            return Disappearance::PendingExpansion;
        }

        self.mark_removed(id);
        Disappearance::Removed
    }

    /// True when `id` vanished while expanding and is awaiting children.
    #[allow(dead_code)]
    pub fn is_pending_expansion(&self, id: i64) -> bool {
        self.items
            .get(&id)
            .is_some_and(|tracked| tracked.pending_expansion && !tracked.removed)
    }

    /// Marks one tracked id as removed (terminal), keeping its last
    /// snapshot for display.
    pub fn mark_removed(&mut self, id: i64) {
        if let Some(tracked) = self.items.get_mut(&id) {
            tracked.removed = true;
            tracked.pending_expansion = false;
        }
    }

    fn drop_id(&mut self, id: i64) {
        self.items.remove(&id);
        self.order.retain(|existing| *existing != id);
    }

    /// True when at least one item is tracked and every tracked item is
    /// terminal. A pending-expansion placeholder blocks this.
    pub fn all_terminal(&self) -> bool {
        !self.items.is_empty()
            && self
                .items
                .values()
                .all(|tracked| is_terminal(&tracked.status()))
    }

    /// The overall outcome once every tracked item is terminal; `None`
    /// while anything is still unfinished (or nothing is tracked). Any
    /// failure dominates, then canceled, then removed.
    pub fn overall_outcome(&self) -> Option<Outcome> {
        if !self.all_terminal() {
            return None;
        }
        let mut outcome = Outcome::Success;
        for tracked in self.items.values() {
            match outcome_of(&tracked.status()) {
                Some(Outcome::Failed) => return Some(Outcome::Failed),
                Some(Outcome::Canceled) if outcome != Outcome::Failed => {
                    outcome = Outcome::Canceled;
                }
                Some(Outcome::Removed) if outcome == Outcome::Success => {
                    outcome = Outcome::Removed;
                }
                _ => {}
            }
        }
        Some(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(id: i64, status: &str, batch: &str) -> Value {
        json!({
            "id": id, "url": format!("https://e.com/{id}"), "title": format!("Item {id}"),
            "status": status, "progress": 10, "batchId": batch,
            "filePath": format!("/dl/{id}.bin")
        })
    }

    #[test]
    fn classify_every_status() {
        assert_eq!(
            classify_item(&json!({"status": "queued"})),
            ItemStatus::Waiting
        );
        assert_eq!(
            classify_item(&json!({"status": "scheduled"})),
            ItemStatus::Waiting
        );
        assert_eq!(
            classify_item(&json!({"status": "expanding"})),
            ItemStatus::ReadingPlaylist
        );
        assert_eq!(
            classify_item(&json!({
                "status": "downloading", "progress": 61.5, "speedBps": 1536,
                "eta": "01:02", "downloadedBytes": 100, "totalBytes": 200
            })),
            ItemStatus::Downloading {
                progress: 61.5,
                speed: "1.5 KB/s".to_string(),
                eta: "01:02".to_string(),
                downloaded: 100,
                total: 200,
            }
        );
        assert_eq!(
            classify_item(&json!({"status": "paused", "progress": 30})),
            ItemStatus::Paused { progress: 30.0 }
        );
        assert_eq!(
            classify_item(&json!({"status": "completed", "filePath": "/dl/a\u{1b}b.bin"})),
            ItemStatus::Done {
                path: "/dl/ab.bin".to_string()
            }
        );
        assert_eq!(
            classify_item(&json!({"status": "error", "error": "HTTP 403\u{7}"})),
            ItemStatus::Failed {
                error: "HTTP 403".to_string()
            }
        );
        assert_eq!(
            classify_item(&json!({"status": "canceled"})),
            ItemStatus::Canceled
        );
        // Unknown/missing statuses keep waiting, never terminal.
        assert_eq!(
            classify_item(&json!({"status": "mystery"})),
            ItemStatus::Waiting
        );
        assert_eq!(classify_item(&json!({})), ItemStatus::Waiting);

        assert!(is_terminal(&ItemStatus::Done { path: "x".into() }));
        assert!(is_terminal(&ItemStatus::Failed { error: "x".into() }));
        assert!(is_terminal(&ItemStatus::Canceled));
        assert!(is_terminal(&ItemStatus::Removed));
        assert!(is_terminal(&ItemStatus::PlaylistAdded));
        assert!(!is_terminal(&ItemStatus::Waiting));
        assert!(!is_terminal(&ItemStatus::ReadingPlaylist));
        assert!(!is_terminal(&ItemStatus::Paused { progress: 1.0 }));
        assert_eq!(outcome_of(&ItemStatus::Paused { progress: 1.0 }), None);
        assert_eq!(
            outcome_of(&ItemStatus::PlaylistAdded),
            Some(Outcome::Success)
        );
        assert_eq!(Outcome::Failed.exit_code(), EXIT_FAILED);
        assert_eq!(Outcome::Success.exit_code(), 0);
    }

    #[test]
    fn paused_is_not_terminal_and_keeps_watching() {
        let mut set = WatchedSet::from_item(&item(1, "paused", "b1"), 1);
        assert!(!set.all_terminal());
        assert_eq!(set.overall_outcome(), None);
        set.observe(&item(1, "completed", "b1"));
        assert!(set.all_terminal());
        assert_eq!(set.overall_outcome(), Some(Outcome::Success));
    }

    #[test]
    fn playlist_expansion_replaces_placeholder_with_children() {
        let mut set = WatchedSet::from_item(&item(10, "expanding", "batch-1"), 10);
        let list = vec![
            item(11, "downloading", "batch-1"),
            item(12, "queued", "batch-1"),
            item(99, "downloading", "other-batch"),
        ];
        let result = set.handle_disappearance(10, &list);
        assert_eq!(
            result,
            Disappearance::Expanded {
                new_ids: vec![11, 12]
            }
        );
        assert_eq!(set.ids(), vec![11, 12]);
        assert_eq!(set.batch_id(), Some("batch-1"));
        assert!(!set.all_terminal());
        // The unrelated item from another batch was not adopted.
        assert_eq!(set.status_of(99), None);

        set.observe(&item(11, "completed", "batch-1"));
        set.observe(&item(12, "completed", "batch-1"));
        assert!(set.all_terminal());
        assert_eq!(set.overall_outcome(), Some(Outcome::Success));
    }

    #[test]
    fn placeholder_without_expanding_history_still_expands_with_children() {
        // Placeholder seen only as queued, then gone with children present.
        let mut set = WatchedSet::from_item(&item(10, "queued", "batch-1"), 10);
        let result = set.handle_disappearance(10, &[item(11, "downloading", "batch-1")]);
        assert!(matches!(result, Disappearance::Expanded { .. }));
        assert_eq!(set.ids(), vec![11]);
    }

    #[test]
    fn removal_of_a_plain_item_is_terminal_removed() {
        let mut set = WatchedSet::from_item(&item(5, "downloading", "b1"), 5);
        let result = set.handle_disappearance(5, &[item(6, "downloading", "other")]);
        assert_eq!(result, Disappearance::Removed);
        assert_eq!(set.status_of(5), Some(ItemStatus::Removed));
        assert!(set.all_terminal());
        assert_eq!(set.overall_outcome(), Some(Outcome::Removed));
        assert_eq!(set.overall_outcome().unwrap().exit_code(), 1);
    }

    #[test]
    fn child_removal_after_expansion_fails_the_batch() {
        let mut set = WatchedSet::from_item(&item(10, "expanding", "batch-1"), 10);
        let _ = set.handle_disappearance(
            10,
            &[
                item(11, "downloading", "batch-1"),
                item(12, "downloading", "batch-1"),
            ],
        );
        // Child 11 is removed by the user; child 12 completes.
        let result = set.handle_disappearance(11, &[item(12, "downloading", "batch-1")]);
        assert_eq!(result, Disappearance::Removed);
        assert!(!set.all_terminal(), "sibling still running");
        set.observe(&item(12, "completed", "batch-1"));
        assert!(set.all_terminal());
        assert_eq!(set.overall_outcome(), Some(Outcome::Removed));
    }

    #[test]
    fn expanding_placeholder_without_children_pends_then_is_removed() {
        let mut set = WatchedSet::from_item(&item(10, "expanding", "batch-1"), 10);
        let first = set.handle_disappearance(10, &[]);
        assert_eq!(first, Disappearance::PendingExpansion);
        assert!(set.is_pending_expansion(10));
        assert!(!set.all_terminal());

        // Children arrive on the next list: expansion wins after all.
        let second = set.handle_disappearance(10, &[item(11, "queued", "batch-1")]);
        assert!(matches!(second, Disappearance::Expanded { .. }));
        assert_eq!(set.ids(), vec![11]);
    }

    #[test]
    fn pending_expansion_expires_to_removed_on_second_disappearance() {
        let mut set = WatchedSet::from_item(&item(10, "expanding", "batch-1"), 10);
        assert_eq!(
            set.handle_disappearance(10, &[]),
            Disappearance::PendingExpansion
        );
        // Still no children on the next poll: removed for good.
        assert_eq!(set.handle_disappearance(10, &[]), Disappearance::Removed);
        assert_eq!(set.status_of(10), Some(ItemStatus::Removed));
        assert!(set.all_terminal());
        assert_eq!(set.overall_outcome(), Some(Outcome::Removed));
    }

    #[test]
    fn first_read_gone_is_playlist_added() {
        match initial_from_status(7, None) {
            InitialObservation::PlaylistAdded => {}
            other => panic!("expected PlaylistAdded, got {other:?}"),
        }
        let present = item(7, "queued", "batch-9");
        match initial_from_status(7, Some(&present)) {
            InitialObservation::Tracked(set) => {
                assert_eq!(set.ids(), vec![7]);
                assert_eq!(set.batch_id(), Some("batch-9"));
                assert_eq!(set.placeholder_id(), Some(7));
            }
            other => panic!("expected Tracked, got {other:?}"),
        }
    }

    #[test]
    fn duplicate_classification() {
        let url = "https://e.com/same";
        let with_url = |id: i64, status: &str, path: &str| json!({"id": id, "url": url, "status": status, "filePath": path, "batchId": "b"});

        // Absent from the queue (history only).
        assert_eq!(
            classify_duplicate(&[item(1, "downloading", "b")], url),
            DuplicateOutcome::AlreadyDownloaded
        );
        assert_eq!(
            classify_duplicate(&[], url),
            DuplicateOutcome::AlreadyDownloaded
        );

        // Unfinished match is followed.
        assert_eq!(
            classify_duplicate(&[with_url(3, "downloading", "")], url),
            DuplicateOutcome::Follow(vec![3])
        );
        // Paused counts as unfinished.
        assert_eq!(
            classify_duplicate(&[with_url(4, "paused", "")], url),
            DuplicateOutcome::Follow(vec![4])
        );
        // Completed match reports its path.
        assert_eq!(
            classify_duplicate(&[with_url(5, "completed", "/dl/done.bin")], url),
            DuplicateOutcome::Completed {
                path: "/dl/done.bin".to_string()
            }
        );
        // Unfinished wins over completed when both exist.
        assert_eq!(
            classify_duplicate(
                &[
                    with_url(5, "completed", "/dl/done.bin"),
                    with_url(6, "queued", "")
                ],
                url
            ),
            DuplicateOutcome::Follow(vec![6])
        );
        // A failed match is followed so its failure surfaces (exit 1).
        assert_eq!(
            classify_duplicate(&[with_url(7, "error", "")], url),
            DuplicateOutcome::Follow(vec![7])
        );
    }

    #[test]
    fn extract_helpers() {
        let list = json!({"items": [{"id": 1}, {"id": 2}]});
        assert_eq!(extract_items(&list).len(), 2);
        assert!(extract_items(&json!({})).is_empty());
        assert_eq!(extract_item(&json!({"item": {"id": 9}})).unwrap()["id"], 9);
        assert_eq!(extract_item(&json!({"item": null})), None);
        assert_eq!(extract_item(&json!({})), None);
    }

    #[test]
    fn outcome_priority_failure_dominates() {
        let mut set = WatchedSet::new(Some("b".to_string()), None);
        set.observe(&item(1, "completed", "b"));
        set.observe(&item(2, "canceled", "b"));
        assert_eq!(set.overall_outcome(), Some(Outcome::Canceled));
        set.observe(&item(3, "error", "b"));
        assert_eq!(set.overall_outcome(), Some(Outcome::Failed));
    }
}
