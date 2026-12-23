//! Choosing an item of the tray's **Plugins** submenu tells the main window
//! which action, by its token; nothing else does.

use std::sync::Arc;
use std::sync::mpsc;

use bitwire_desktop::tray::choose;
use tauri::test::MockRuntime;
use tauri::{App, Listener, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use super::support::{FakeDesk, app};

/// A mock app with a main window and another, each told what is emitted to its own label.
struct Windows {
    app: App<MockRuntime>,
    heard_by_main: mpsc::Receiver<String>,
    heard_by_other: mpsc::Receiver<String>,
    _windows: [WebviewWindow<MockRuntime>; 2],
    _dir: tempfile::TempDir,
}

fn listening() -> Windows {
    let desk = Arc::new(FakeDesk::default());
    let dir = tempfile::tempdir().expect("temp dir");
    let app = app(&desk, dir.path());
    let open = |label: &str| {
        let window = WebviewWindowBuilder::new(&app, label, WebviewUrl::default())
            .build()
            .expect("window");
        let (sender, heard) = mpsc::channel();
        window.listen("plugin-action", move |event| {
            drop(sender.send(event.payload().to_owned()));
        });
        (window, heard)
    };
    let ((main, heard_by_main), (other, heard_by_other)) = (open("main"), open("settings"));
    Windows {
        app,
        heard_by_main,
        heard_by_other,
        _windows: [main, other],
        _dir: dir,
    }
}

#[tokio::test]
async fn choosing_an_item_hands_its_token_to_the_main_window_alone() {
    let windows = listening();

    choose(windows.app.handle(), "plugin:4.2").await.expect("chosen");

    assert_eq!(windows.heard_by_main.try_recv().as_deref(), Ok("\"4.2\""));
    assert!(windows.heard_by_other.try_recv().is_err());
}

#[tokio::test]
async fn an_id_that_is_no_token_tells_no_window() {
    let windows = listening();

    choose(windows.app.handle(), "plugin:two words")
        .await
        .expect("ignored");
    choose(windows.app.handle(), "plugin:").await.expect("ignored");

    assert!(windows.heard_by_main.try_recv().is_err());
    assert!(windows.heard_by_other.try_recv().is_err());
}

mod listing {
    //! The command the main window lists the tray's actions through, called as
    //! a web view calls it, from the windows of a mock app.

    use bitwire_desktop::tray::Tray;
    use bitwire_desktop::tray::face::{Entry, Link};
    use bitwire_desktop::tray::plugins::{MAX_BODY, handler, on_page_load};
    use serde_json::{Value, json};
    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets};
    use tauri::webview::{InvokeRequest, PageLoadEvent};
    use tauri::{App, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

    struct Windows {
        app: App<MockRuntime>,
        main: WebviewWindow<MockRuntime>,
        other: WebviewWindow<MockRuntime>,
    }

    fn windows() -> Windows {
        let app = mock_builder()
            .invoke_handler(handler())
            .build(mock_context(noop_assets()))
            .expect("app");
        app.manage(Tray::default());
        app.state::<Tray>().set_link(Link::Connected);
        let open = |label: &str| {
            WebviewWindowBuilder::new(&app, label, WebviewUrl::default())
                .build()
                .expect("window")
        };
        let (main, other) = (open("main"), open("settings"));
        Windows { app, main, other }
    }

    fn call(window: &WebviewWindow<MockRuntime>, body: InvokeBody) -> Result<Value, Value> {
        let request = InvokeRequest {
            cmd: "set_tray_plugins".into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "tauri://localhost".parse().expect("url"),
            body,
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        };
        get_ipc_response(window, request).map(|told| told.deserialize().expect("tokens"))
    }

    fn listed(app: &App<MockRuntime>) -> bool {
        let (face, _) = app.state::<Tray>().face_at(false, 0);
        face.menu
            .iter()
            .any(|entry| matches!(entry, Entry::Submenu { text, .. } if text == "Plugins"))
    }

    fn one_action() -> InvokeBody {
        let groups = json!([{ "name": "GitHub", "items": [{ "token": "7.0", "label": "Check" }] }]);
        InvokeBody::Raw(groups.to_string().into_bytes())
    }

    #[test]
    fn the_main_window_lists_the_actions() {
        let windows = windows();

        assert_eq!(call(&windows.main, one_action()), Ok(json!(["7.0"])));

        assert!(listed(&windows.app));
    }

    #[test]
    fn the_answer_names_the_tokens_the_menu_lists() {
        let windows = windows();
        let sent = json!([
            { "name": "GitHub", "items": [
                { "token": "7.0", "label": "Check" },
                { "token": "gh/open", "label": "Not a token" },
                { "token": "7.2", "label": "\u{200B}" },
                { "token": "7.3", "label": "Open" }
            ] }
        ]);

        let kept = call(&windows.main, InvokeBody::Raw(sent.to_string().into_bytes()));

        assert_eq!(kept, Ok(json!(["7.0", "7.3"])));
    }

    #[test]
    fn another_window_is_refused_and_lists_nothing() {
        let windows = windows();

        let refused = call(&windows.other, one_action());

        assert_eq!(refused, Err(json!({ "kind": "notMainWindow" })));
        assert!(!listed(&windows.app));
    }

    #[test]
    fn a_body_over_the_cap_is_refused_before_it_is_parsed() {
        let windows = windows();
        let not_json = vec![b'{'; MAX_BODY + 1];

        let refused = call(&windows.main, InvokeBody::Raw(not_json));

        let limit = json!({ "kind": "tooLarge", "limit": MAX_BODY });
        assert_eq!(refused, Err(limit));
        assert!(!listed(&windows.app));
    }

    #[test]
    fn a_list_of_exactly_the_cap_is_read() {
        let windows = windows();
        let mut body = one_action();
        let InvokeBody::Raw(bytes) = &mut body else {
            unreachable!()
        };
        bytes.resize(MAX_BODY, b' ');

        assert_eq!(call(&windows.main, body), Ok(json!(["7.0"])));

        assert!(listed(&windows.app));
    }

    #[test]
    fn what_is_not_bytes_or_not_a_list_is_refused() {
        let windows = windows();

        let json = call(&windows.main, InvokeBody::Json(json!([])));
        let malformed = call(&windows.main, InvokeBody::Raw(b"{\"name\":1}".to_vec()));

        assert_eq!(json, Err(json!({ "kind": "notBytes" })));
        assert_eq!(malformed, Err(json!({ "kind": "malformed" })));
    }

    #[test]
    fn the_main_page_starting_to_load_empties_the_submenu() {
        let windows = windows();
        assert_eq!(call(&windows.main, one_action()), Ok(json!(["7.0"])));

        on_page_load(windows.app.handle(), "main", PageLoadEvent::Started);

        assert!(!listed(&windows.app));
    }

    #[test]
    fn nothing_else_loading_empties_it() {
        let windows = windows();
        assert_eq!(call(&windows.main, one_action()), Ok(json!(["7.0"])));

        on_page_load(windows.app.handle(), "main", PageLoadEvent::Finished);
        on_page_load(windows.app.handle(), "settings", PageLoadEvent::Started);

        assert!(listed(&windows.app));
    }
}
