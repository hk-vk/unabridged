//! Library (owned titles) models for `GET /1.0/library`.

use serde::{Deserialize, Serialize};

use super::product::{ListeningStatus, Product};

/// Library bookkeeping for an owned title (`library_status`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LibraryStatus {
    /// When the title was added to the library (RFC 3339).
    #[serde(default)]
    pub date_added: Option<String>,
    /// Pre-ordered and not yet released.
    #[serde(default)]
    pub is_preordered: Option<bool>,
    /// Purchase still being processed.
    #[serde(default)]
    pub is_pending: Option<bool>,
}

/// A title in the signed-in customer's library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryItem {
    /// Title metadata.
    #[serde(flatten)]
    pub product: Product,
    /// Purchase timestamp (RFC 3339).
    #[serde(default)]
    pub purchase_date: Option<String>,
    /// Library bookkeeping.
    #[serde(default)]
    pub library_status: Option<LibraryStatus>,
    /// Percent listened (`percent_complete` group).
    #[serde(default)]
    pub percent_complete: Option<f64>,
    /// Marked finished (`is_finished` group).
    #[serde(default)]
    pub is_finished: Option<bool>,
    /// Detailed progress (`listening_status` group).
    #[serde(default)]
    pub listening_status: Option<ListeningStatus>,
    /// `Active` or `Revoked` (returned).
    #[serde(default)]
    pub status: Option<String>,
    /// How the title was acquired (`Purchase`, `Free`, `AYCL`, ...).
    #[serde(default)]
    pub origin_type: Option<String>,
    /// Parent ASIN for podcast episodes and parts of multi-part books.
    #[serde(default)]
    pub parent_asin: Option<String>,
    /// Set when the title comes with a companion PDF (maps, charts, notes);
    /// fetch it with [`crate::client::Audible::download_pdf`] (`pdf_url` group).
    #[serde(default)]
    pub pdf_url: Option<String>,
}

impl std::ops::Deref for LibraryItem {
    type Target = Product;
    fn deref(&self) -> &Product {
        &self.product
    }
}

impl LibraryItem {
    /// Whether the listener can still play this title.
    ///
    /// A returned title can stay in the library response with `status`
    /// still `Active` while every `customer_rights` flag is switched off.
    /// Pre-orders and pending purchases are not playable yet, but stay in
    /// the library. Unknown rights (not requested) are treated as owned.
    pub fn is_entitled(&self) -> bool {
        if self.status.as_deref() == Some("Revoked") {
            return false;
        }
        let awaiting = self.library_status.as_ref().is_some_and(|status| {
            status.is_preordered == Some(true) || status.is_pending == Some(true)
        });
        awaiting
            || self
                .customer_rights
                .as_ref()
                .and_then(|rights| rights.is_consumable)
                .unwrap_or(true)
    }
}

/// One page of library results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryPage {
    /// Items on this page.
    pub items: Vec<LibraryItem>,
    /// Total items across all pages, from the `Total-Count` header.
    pub total_count: Option<u64>,
    /// 1-based page number that was requested.
    pub page: u32,
    /// Page size that was requested.
    pub page_size: u32,
}

impl LibraryPage {
    /// Whether another page is likely to follow.
    pub fn has_more(&self) -> bool {
        match self.total_count {
            Some(total) => u64::from(self.page) * u64::from(self.page_size) < total,
            None => self.items.len() as u64 >= u64::from(self.page_size),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(fields: serde_json::Value) -> LibraryItem {
        let mut value = serde_json::json!({ "asin": "B071VQ7JP4" });
        for (key, field) in fields.as_object().unwrap() {
            value[key] = field.clone();
        }
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn a_returned_title_with_rights_withdrawn_is_not_entitled() {
        let returned = item(serde_json::json!({
            "status": "Active",
            "origin_type": "Purchase",
            "customer_rights": {
                "is_consumable": false,
                "is_consumable_offline": false,
                "is_consumable_indefinitely": false
            }
        }));
        assert!(!returned.is_entitled());
    }

    #[test]
    fn owned_unknown_and_awaiting_titles_stay_in_the_library() {
        let owned = item(serde_json::json!({
            "status": "Active",
            "customer_rights": { "is_consumable": true }
        }));
        assert!(owned.is_entitled());
        assert!(item(serde_json::json!({ "status": "Active" })).is_entitled());
        let preordered = item(serde_json::json!({
            "status": "Active",
            "library_status": { "is_preordered": true },
            "customer_rights": { "is_consumable": false }
        }));
        assert!(preordered.is_entitled());
        let pending = item(serde_json::json!({
            "status": "Active",
            "library_status": { "is_pending": true },
            "customer_rights": { "is_consumable": false }
        }));
        assert!(pending.is_entitled());
        assert!(
            !item(serde_json::json!({
                "status": "Revoked",
                "customer_rights": { "is_consumable": true }
            }))
            .is_entitled()
        );
    }
}
