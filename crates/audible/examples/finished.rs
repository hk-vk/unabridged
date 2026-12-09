//! Reads or sets a title's finished mark on Audible with the app's saved
//! sign-in: `cargo run --example finished -- get [ASIN] | mark ASIN | unmark ASIN`.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
#[tokio::main]
async fn main() {
    use std::sync::Arc;

    use audible::credentials::{CredentialStore, FileStore};

    let dir = std::path::PathBuf::from(std::env::var("HOME").unwrap())
        .join("Library/Application Support/Better Audible/Credentials");
    let store: Arc<dyn CredentialStore> = Arc::new(FileStore::new(dir));
    let client = audible::Audible::from_store(store, "default")
        .unwrap()
        .expect("signed in");
    let args: Vec<String> = std::env::args().skip(1).collect();
    match (args.first().map(String::as_str), args.get(1)) {
        (Some("get"), asin) => {
            for status in client.finished_statuses().await.unwrap() {
                if asin.is_none_or(|asin| status.asin.as_ref() == asin) {
                    println!("{} {}", status.asin, status.is_marked_as_finished);
                }
            }
        }
        (Some(action @ ("mark" | "unmark")), Some(asin)) => {
            let asin = audible::Asin::new(asin.clone()).unwrap();
            client.set_finished(&asin, action == "mark").await.unwrap();
            println!("{action}ed {asin}");
        }
        _ => println!("usage: get [ASIN] | mark ASIN | unmark ASIN"),
    }
}
