use std::sync::{Arc, Mutex};

use anyhow::{Context as _, Result, ensure};
use x11rb::CURRENT_TIME;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent,
    SelectionRequestEvent, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        CLIPBOARD,
        TARGETS,
        UTF8_STRING,
        TEXT,
        HTML: b"text/html",
        PLAIN: b"text/plain",
        PLAIN_UTF8: b"text/plain;charset=utf-8",
    }
}

#[derive(Default)]
struct Content {
    html: Vec<u8>,
    plain: Vec<u8>,
}

/// Owns the X11 clipboard while it lives: X11 programs fetch a paste from the program that copied.
pub struct RichClipboard {
    connection: Arc<RustConnection>,
    window: Window,
    atoms: Atoms,
    content: Arc<Mutex<Content>>,
}

impl RichClipboard {
    pub fn new() -> Result<Self> {
        let (connection, screen) = x11rb::connect(None).context("sem conexão com o servidor X11")?;
        let atoms = Atoms::new(&connection)?.reply()?;
        let root = connection.setup().roots[screen].root;
        let window = connection.generate_id()?;
        let events = CreateWindowAux::new().event_mask(EventMask::STRUCTURE_NOTIFY);
        connection
            .create_window(0, window, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &events)?
            .check()?;

        let connection = Arc::new(connection);
        let content = Arc::new(Mutex::new(Content::default()));
        let server = Server {
            connection: connection.clone(),
            atoms,
            content: content.clone(),
        };
        std::thread::Builder::new().name("clipboard".into()).spawn(move || server.run())?;
        Ok(Self {
            connection,
            window,
            atoms,
            content,
        })
    }

    pub fn set(&mut self, html: String, plain: String) -> Result<()> {
        *self.content.lock().unwrap() = Content {
            html: html.into_bytes(),
            plain: plain.into_bytes(),
        };
        self.connection
            .set_selection_owner(self.window, self.atoms.CLIPBOARD, CURRENT_TIME)?
            .check()?;
        let owner = self.connection.get_selection_owner(self.atoms.CLIPBOARD)?.reply()?.owner;
        ensure!(owner == self.window, "outro programa está usando a área de transferência");
        Ok(())
    }
}

impl Drop for RichClipboard {
    /// Destroying the window releases the clipboard and tells the server thread to stop.
    fn drop(&mut self) {
        let _ = self.connection.destroy_window(self.window);
        let _ = self.connection.flush();
    }
}

struct Server {
    connection: Arc<RustConnection>,
    atoms: Atoms,
    content: Arc<Mutex<Content>>,
}

impl Server {
    fn run(self) {
        while let Ok(event) = self.connection.wait_for_event() {
            match event {
                // A requester that vanished mid-paste must not stop later pastes.
                Event::SelectionRequest(request) => drop(self.answer(&request)),
                Event::DestroyNotify(_) => return,
                _ => {}
            }
        }
    }

    fn answer(&self, request: &SelectionRequestEvent) -> Result<()> {
        // Old clients leave the property empty and expect the target's name to be used.
        let property = if request.property == x11rb::NONE {
            request.target
        } else {
            request.property
        };
        let property = if self.write(request, property)? { property } else { x11rb::NONE };
        let reply = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: request.time,
            requestor: request.requestor,
            selection: request.selection,
            target: request.target,
            property,
        };
        self.connection.send_event(false, request.requestor, EventMask::NO_EVENT, reply)?;
        self.connection.flush()?;
        Ok(())
    }

    /// Everything listed under TARGETS is served here, from the same table.
    fn write(&self, request: &SelectionRequestEvent, property: Atom) -> Result<bool> {
        let a = &self.atoms;
        let plain_types = [a.UTF8_STRING, a.PLAIN_UTF8, a.PLAIN, a.TEXT];
        if request.target == a.TARGETS {
            let targets = [&[a.TARGETS, a.HTML], &plain_types[..]].concat();
            self.connection
                .change_property32(PropMode::REPLACE, request.requestor, property, AtomEnum::ATOM, &targets)?
                .check()?;
            return Ok(true);
        }
        let content = self.content.lock().unwrap();
        let (kind, bytes) = match request.target {
            t if t == a.HTML => (t, &content.html),
            t if t == a.TEXT => (a.UTF8_STRING, &content.plain),
            t if plain_types.contains(&t) => (t, &content.plain),
            _ => return Ok(false),
        };
        self.connection
            .change_property8(PropMode::REPLACE, request.requestor, property, kind, bytes)?
            .check()?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs an X server: `cargo test -p rich-clipboard -- --ignored`.
    #[test]
    #[ignore]
    fn dropping_it_releases_the_clipboard_and_stops_the_server() {
        let mut clipboard = RichClipboard::new().unwrap();
        clipboard.set("<b>a</b>".into(), "a".into()).unwrap();
        let (watcher, _) = x11rb::connect(None).unwrap();
        let (content, selection) = (Arc::downgrade(&clipboard.content), clipboard.atoms.CLIPBOARD);
        drop(clipboard);
        for _ in 0..100 {
            let owner = watcher.get_selection_owner(selection).unwrap().reply().unwrap().owner;
            if owner == x11rb::NONE && content.strong_count() == 0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the clipboard is still owned or the server thread still runs");
    }
}
