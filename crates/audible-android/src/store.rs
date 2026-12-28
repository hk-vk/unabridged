//! The countries' Audible stores.

use audible::{Endpoints, Marketplace};

use crate::error::BridgeError;

/// One country's Audible store. An account belongs to one.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Store {
    /// Audible's short country code: `us`, `uk`.
    pub code: String,
    /// The country's name.
    pub name: String,
}

impl From<Marketplace> for Store {
    fn from(marketplace: Marketplace) -> Self {
        Self {
            code: marketplace.country_code().to_owned(),
            name: marketplace.display_name().to_owned(),
        }
    }
}

/// Every store, in the order to list them.
#[uniffi::export]
pub fn stores() -> Vec<Store> {
    Marketplace::ALL.into_iter().map(Store::from).collect()
}

pub(crate) fn marketplace(code: &str) -> Result<Marketplace, BridgeError> {
    Ok(code.parse()?)
}

/// Where a store's servers are.
pub(crate) fn endpoints(marketplace: Marketplace) -> Endpoints {
    #[cfg(feature = "mock-server")]
    if let Some(endpoints) = crate::mock_server::endpoints() {
        return endpoints;
    }
    marketplace.endpoints()
}
