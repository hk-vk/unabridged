//! What the bridge's tests share: a signed-in account on a mock server.

use std::sync::{Arc, Mutex};

use audible::auth::{CodeVerifier, DeviceSerial};
use audible::{Endpoints, Marketplace};
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::account::Account;
use crate::sign_in::SignIn;
use crate::vault::{Vault, VaultError};

pub(crate) const ADDRESS: &str =
    "https://www.amazon.com/ap/maplanding?openid.oa2.authorization_code=ANcode";

#[derive(Default)]
pub(crate) struct MemoryVault(Mutex<Option<Vec<u8>>>);

impl Vault for MemoryVault {
    fn load(&self) -> Result<Option<Vec<u8>>, VaultError> {
        Ok(self.0.lock().unwrap().clone())
    }

    fn save(&self, secret: Vec<u8>) -> Result<(), VaultError> {
        *self.0.lock().unwrap() = Some(secret);
        Ok(())
    }

    fn delete(&self) -> Result<(), VaultError> {
        *self.0.lock().unwrap() = None;
        Ok(())
    }
}

/// A recorded answer from the Audible crate's own tests.
pub(crate) fn fixture(name: &str) -> String {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../audible/tests/fixtures");
    std::fs::read_to_string(format!("{folder}/{name}")).unwrap()
}

/// The file the recorded licence is for.
pub(crate) fn encrypted() -> Vec<u8> {
    std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/sine.aaxc"
    ))
    .unwrap()
}

/// An attempt with the serial the recorded answers were made for.
pub(crate) fn attempt(server: &MockServer) -> SignIn {
    SignIn::at(
        Marketplace::UnitedStates,
        Endpoints::all(&server.uri()),
        DeviceSerial::new("Ab3dEf6hIj9kLm2nOp5qRs8tUv1wXy4zAb7cDe0f").unwrap(),
        CodeVerifier::generate(),
    )
}

pub(crate) async fn sign_in(server: &MockServer, vault: Arc<MemoryVault>) -> Arc<Account> {
    let attempt = attempt(server);
    let key = fixture("test_rsa_key.pem")
        .replace("\r\n", "\n")
        .replace('\n', "\\n");
    let answer = fixture("register_response.json").replace("PRIVATE_KEY_PLACEHOLDER", &key);
    Mock::given(path("/auth/register"))
        .respond_with(ResponseTemplate::new(200).set_body_string(answer))
        .mount(server)
        .await;
    attempt.finish(ADDRESS.into(), vault).await.unwrap()
}
