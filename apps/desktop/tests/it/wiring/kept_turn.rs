//! Connecting installs the kept update under the updates turn, taken before
//! the session (#461); if a check or install holds the turn, connecting
//! leaves the update alone and goes on.

use std::future::{Future, ready as resolved};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use bitwire_desktop::session::{self, Connection};
use bitwire_desktop::update::{self, Kept, KeptPackage, Status, Taken, Updates};
use tauri::test::MockRuntime;
use tauri::{AppHandle, Manager};

use super::support::{FakeDesk, app, engine};

#[derive(Default)]
struct Watched {
    takes: Mutex<Vec<bool>>,
}

impl Watched {
    fn takes(&self) -> Vec<bool> {
        self.takes.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl Kept<MockRuntime> for Watched {
    type Package = ();

    fn take(&self, app: &AppHandle<MockRuntime>, _: &Path) -> Result<Taken<()>, String> {
        let is_free = app.state::<Updates>().try_turn().is_some();
        self.takes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(is_free);
        Ok(Taken::Nothing)
    }

    fn install(&self, _: &AppHandle<MockRuntime>, (): ()) -> impl Future<Output = Result<(), String>> + Send {
        resolved(Ok(()))
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn connecting_takes_the_kept_update_under_the_updates_turn() {
    let running = engine().await;
    let app = app(&Arc::new(FakeDesk::default()), &running.data_dir);
    let kept = Watched::default();

    let joined = session::connect_from(app.handle(), &app.state::<Connection>(), &kept).await;

    assert!(joined.is_ok(), "{:?}", joined.err());
    assert_eq!(kept.takes(), [false], "taken while a check could start");
    assert!(
        app.state::<Updates>().try_turn().is_some(),
        "the turn is still held"
    );
    running.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn connecting_while_a_check_holds_the_turn_leaves_the_kept_update_alone() {
    let running = engine().await;
    let app = app(&Arc::new(FakeDesk::default()), &running.data_dir);
    let folder = running.data_dir.join("updates");
    std::fs::create_dir_all(&folder).expect("folder");
    std::fs::write(folder.join("release.json"), "not a release").expect("release");
    std::fs::write(folder.join("package"), "not a package").expect("package");
    let ready = Status::Ready {
        version: "1.1.0".to_owned(),
        notes: None,
        release_url: "https://github.com/carlelieser/bitwire/releases/tag/v1.1.0".to_owned(),
    };
    update::set(app.handle(), ready.clone());
    let updates = app.state::<Updates>();
    let check = updates.try_turn().expect("a free turn");

    let joined = session::connect_from(app.handle(), &app.state::<Connection>(), &KeptPackage).await;

    assert!(joined.is_ok(), "{:?}", joined.err());
    let read = |name| std::fs::read_to_string(folder.join(name)).ok();
    assert_eq!(read("release.json").as_deref(), Some("not a release"));
    assert_eq!(read("package").as_deref(), Some("not a package"));
    assert_eq!(update::update_status(app.state::<Updates>()), ready);
    drop(check);
    running.engine.shutdown().await;
}
