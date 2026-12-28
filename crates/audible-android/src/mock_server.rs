//! For tests on a device: a stand-in for Audible's servers.

use std::sync::Mutex;

use audible::Endpoints;

use crate::error::BridgeError;
use crate::runtime::run;

static ADDRESS: Mutex<Option<String>> = Mutex::new(None);

/// Sends everything made after this call to `address` instead of Audible.
#[uniffi::export]
pub fn use_mock_server(address: String) {
    if let Ok(mut current) = ADDRESS.lock() {
        *current = Some(address);
    }
}

pub(crate) fn endpoints() -> Option<Endpoints> {
    let address = ADDRESS.lock().ok()?;
    address.as_deref().map(Endpoints::all)
}

/// The status `url` answers with, to try name lookup and TLS on a device.
#[uniffi::export]
pub async fn http_status(url: String) -> Result<u16, BridgeError> {
    run(async move {
        let answer = reqwest::get(url).await.map_err(audible::Error::from)?;
        Ok(answer.status().as_u16())
    })
    .await
}
