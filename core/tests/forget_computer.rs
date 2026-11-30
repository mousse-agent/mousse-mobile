//! Forget deletes one computer's local state and nothing that belongs to another.

use mousse_mobile_core::{
    IdentityError, MobileComposer, MobileIdentity, MobilePhoto, MobileSessions, PairingError,
    PlatformIdentitySigner,
};
use mousse_net_core::identity::SoftwareKey;
use mousse_net_io::{
    rng::{os_rng, random_bytes},
    store::{hex, PeerRecord},
};
use std::{fs, path::PathBuf, sync::Arc};

struct Key(SoftwareKey);

impl PlatformIdentitySigner for Key {
    fn public_key_sec1(&self) -> Result<Vec<u8>, IdentityError> {
        Ok(self.0.public_key().as_bytes().to_vec())
    }

    fn sign_der(&self, record: Vec<u8>) -> Result<Vec<u8>, IdentityError> {
        Ok(self.0.sign_raw(&record).to_der())
    }
}

struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn computer(identity: &MobileIdentity, name: &str) -> String {
    let pin = hex(SoftwareKey::generate(&mut os_rng()).public_key().as_bytes());
    identity
        .peers()
        .upsert(PeerRecord {
            identity: pin.clone(),
            name: name.into(),
            role: "owner".into(),
            routes: Vec::new(),
            last_route: None,
            addresses: vec!["tcp://192.0.2.1:9".into()],
            offered: Vec::new(),
            paired_at: 1_800_000_000,
        })
        .unwrap();
    pin
}

#[tokio::test]
async fn forgetting_one_computer_keeps_the_other_pairing() {
    let home = Home(std::env::temp_dir().join(hex(&random_bytes::<16>())));
    fs::create_dir(&home.0).unwrap();
    let key = SoftwareKey::generate(&mut os_rng());
    let identity =
        MobileIdentity::new(Box::new(Key(key)), home.0.to_str().unwrap().into()).unwrap();
    let a = computer(&identity, "Computer A");
    let b = computer(&identity, "Computer B");
    for pin in [&a, &b] {
        let relay = home.0.join("caller-relay").join(pin);
        fs::create_dir_all(&relay).unwrap();
        fs::write(relay.join("credentials"), b"{}").unwrap();
    }
    let sessions = MobileSessions::new(identity.clone(), "Phone".into()).unwrap();
    sessions.peers_changed().unwrap();
    // Not in the foreground: each send stays in its computer's outbox.
    for pin in [&a, &b] {
        let composer = MobileComposer::new(sessions.clone(), pin.clone(), "thread".into());
        let _ = composer
            .clone()
            .send("Unsent".into(), Vec::<MobilePhoto>::new())
            .await;
        assert!(composer.has_pending());
    }
    let names = |sessions: &Arc<MobileSessions>| {
        let mut names: Vec<_> = sessions
            .statuses()
            .computers
            .into_iter()
            .map(|computer| computer.name)
            .collect();
        names.sort();
        names
    };
    assert_eq!(names(&sessions), ["Computer A", "Computer B"]);

    sessions.forget(a.clone()).unwrap();

    assert_eq!(names(&sessions), ["Computer B"]);
    let peers = identity.peers().load().unwrap();
    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].identity, b);
    assert!(!home.0.join("caller-relay").join(&a).exists());
    assert!(home
        .0
        .join("caller-relay")
        .join(&b)
        .join("credentials")
        .is_file());
    assert!(!MobileComposer::new(sessions.clone(), a.clone(), "thread".into()).has_pending());
    assert!(MobileComposer::new(sessions.clone(), b.clone(), "thread".into()).has_pending());
    // The phone's key and its other pairing survive a reopen.
    drop(sessions);
    let reopened = MobileSessions::new(identity.clone(), "Phone".into()).unwrap();
    reopened.peers_changed().unwrap();
    assert_eq!(names(&reopened), ["Computer B"]);
    assert!(identity.check_session().is_ok());

    // Only a stored identity in its exact form is accepted.
    for wrong in [String::new(), "../outbox".into(), b.to_uppercase()] {
        assert_eq!(reopened.forget(wrong), Err(PairingError::WrongState));
    }
    assert_eq!(identity.peers().load().unwrap().len(), 1);
}
