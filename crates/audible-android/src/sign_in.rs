//! Signing in through the person's own browser.

use std::sync::Arc;

use audible::auth::{CodeVerifier, DeviceSerial, LoginSession};
use audible::credentials::CredentialStore;
use audible::{Audible, Endpoints, Marketplace};
use serde::{Deserialize, Serialize};

use crate::account::Account;
use crate::error::BridgeError;
use crate::runtime::run;
use crate::store::{self, Store};
use crate::vault::{PROFILE, Vault, VaultStore};

/// One attempt to sign in. The app never sees the password: Amazon's own page
/// asks for it, and ends on an address that this turns into an account.
#[derive(uniffi::Object)]
pub struct SignIn {
    session: LoginSession,
}

/// What an attempt needs to go on after Android closed the app.
#[derive(Serialize, Deserialize)]
struct Saved {
    store: String,
    serial: DeviceSerial,
    verifier: String,
}

#[uniffi::export]
impl SignIn {
    /// Starts an attempt for the store with this country code.
    #[uniffi::constructor]
    pub fn new(store: String) -> Result<Self, BridgeError> {
        let marketplace = store::marketplace(&store)?;
        Ok(Self::at(
            marketplace,
            store::endpoints(marketplace),
            DeviceSerial::generate(),
            CodeVerifier::generate(),
        ))
    }

    /// Goes on with an attempt from [`Self::saved`].
    #[uniffi::constructor]
    pub fn resume(saved: Vec<u8>) -> Result<Self, BridgeError> {
        let saved: Saved = serde_json::from_slice(&saved)
            .map_err(|_| BridgeError::Other("the saved attempt is unreadable".into()))?;
        let marketplace = store::marketplace(&saved.store)?;
        Ok(Self::at(
            marketplace,
            store::endpoints(marketplace),
            saved.serial,
            CodeVerifier::from_string(saved.verifier),
        ))
    }

    /// The attempt, to keep in a vault until it ends. Secret.
    pub fn saved(&self) -> Result<Vec<u8>, BridgeError> {
        serde_json::to_vec(&Saved {
            store: self.session.marketplace().country_code().to_owned(),
            serial: self.session.serial().clone(),
            verifier: self.session.verifier().as_str().to_owned(),
        })
        .map_err(|_| BridgeError::Other("the attempt can't be saved".into()))
    }

    /// The store being signed in to.
    pub fn store(&self) -> Store {
        self.session.marketplace().into()
    }

    /// Amazon's sign-in page, to open in a browser.
    pub fn page(&self) -> Result<String, BridgeError> {
        Ok(self.session.authorization_url()?.into())
    }

    /// Finishes with the address Amazon ended on, and keeps the account in
    /// `vault`. A wrong address changes nothing, so another can follow.
    pub async fn finish(
        &self,
        address: String,
        vault: Arc<dyn Vault>,
    ) -> Result<Arc<Account>, BridgeError> {
        self.check(&address)?;
        let session = self.session.clone();
        run(async move {
            let saved: Arc<dyn CredentialStore> = Arc::new(VaultStore::new(vault));
            let client = Audible::sign_in(&session, address.trim(), saved.clone(), PROFILE).await?;
            let endpoints = session.endpoints().clone();
            let account = Account::new(client.credentials().await, endpoints, saved)?;
            Ok(Arc::new(account))
        })
        .await
    }
}

impl SignIn {
    pub(crate) fn at(
        marketplace: Marketplace,
        endpoints: Endpoints,
        serial: DeviceSerial,
        verifier: CodeVerifier,
    ) -> Self {
        Self {
            session: LoginSession::with_parts(marketplace, endpoints, serial, verifier),
        }
    }

    fn check(&self, address: &str) -> Result<(), BridgeError> {
        let address = reqwest::Url::parse(address.trim()).map_err(|_| BridgeError::WrongPage)?;
        if address.scheme() != "https" || !LoginSession::is_redirect(address.as_str()) {
            return Err(BridgeError::WrongPage);
        }
        let expected = format!("www.amazon.{}", self.session.marketplace().domain());
        match address.host_str() {
            Some(host) if host == expected => Ok(()),
            Some(host) if host.starts_with("www.amazon.") => Err(BridgeError::WrongStore),
            _ => Err(BridgeError::WrongPage),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "/ap/maplanding?openid.oa2.authorization_code=ANcode";

    fn attempt() -> SignIn {
        SignIn::new("uk".into()).unwrap()
    }

    #[test]
    fn takes_only_the_address_the_chosen_store_ends_on() {
        let check = |address: &str| attempt().check(address);
        assert!(check(&format!(" https://www.amazon.co.uk{CODE}\n")).is_ok());
        for wrong in [
            "",
            "not an address",
            "https://www.amazon.co.uk/ap/signin?openid.mode=checkid_setup",
            &format!("http://www.amazon.co.uk{CODE}"),
            &format!("https://www.amazon.co.uk.example.com{CODE}x").replace("www.", ""),
        ] {
            assert!(
                matches!(check(wrong), Err(BridgeError::WrongPage)),
                "{wrong}"
            );
        }
        assert!(matches!(
            check(&format!("https://www.amazon.com{CODE}")),
            Err(BridgeError::WrongStore)
        ));
    }

    #[test]
    fn an_attempt_goes_on_after_the_app_was_closed() {
        let before = attempt();
        let after = SignIn::resume(before.saved().unwrap()).unwrap();
        assert_eq!(after.page().unwrap(), before.page().unwrap());
        assert_eq!(after.saved().unwrap(), before.saved().unwrap());
    }
}
