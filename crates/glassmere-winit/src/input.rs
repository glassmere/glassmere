//! Keyboard and clipboard input of a window: winit key events become core
//! events, text edits and editor commands, with the platform's shortcut
//! modifier (Command on macOS, Ctrl elsewhere), and copy, cut and paste go
//! through the system clipboard.
use crate::application::{Application, modifiers_of};
use glassmere_core::{
    Action, Clip, Context, EditorCommand, Event, Key, NodeId, Role, ShortcutKey, TextEdit, TextMove,
};
use glassmere_devtools::Recorder;
#[cfg(feature = "images")]
use glassmere_scene::Image;
use winit::{
    event::{ElementState, KeyEvent},
    keyboard::{Key as WinitKey, KeyCode, ModifiersState, NamedKey, PhysicalKey},
};

/// What a key press comes to: an event for the window, or a clipboard
/// operation the host carries out.
enum Command {
    Input(Event),
    Copy,
    Cut,
    Paste,
}

/// The window lost or regained the keyboard. Losing it remembers the focused
/// node in `restore` and tells the context; regaining it focuses that node
/// again unless something else took focus meanwhile.
pub(super) fn window_focus(
    context: &mut Context,
    restore: &mut Option<NodeId>,
    focused: bool,
) -> bool {
    if focused {
        restore
            .take()
            .is_some_and(|id| context.focused().is_none() && context.action(id, Action::Focus))
    } else {
        // Save the owner, not an ephemeral popup item that is about to disappear.
        *restore = context
            .focused()
            .and_then(|id| context.node(id))
            .map(|node| {
                if matches!(
                    node.semantics.role,
                    glassmere_core::Role::Option | glassmere_core::Role::MenuItem
                ) {
                    node.parent
                        .and_then(|id| context.node(id))
                        .and_then(|panel| panel.parent)
                        .unwrap_or(node.id)
                } else {
                    node.id
                }
            });
        context.event(Event::FocusLost)
    }
}

/// Winit's function keys in order: the position plus one is the number of
/// `Key::F`, F2 included.
const FUNCTION_KEYS: [NamedKey; 24] = [
    NamedKey::F1,
    NamedKey::F2,
    NamedKey::F3,
    NamedKey::F4,
    NamedKey::F5,
    NamedKey::F6,
    NamedKey::F7,
    NamedKey::F8,
    NamedKey::F9,
    NamedKey::F10,
    NamedKey::F11,
    NamedKey::F12,
    NamedKey::F13,
    NamedKey::F14,
    NamedKey::F15,
    NamedKey::F16,
    NamedKey::F17,
    NamedKey::F18,
    NamedKey::F19,
    NamedKey::F20,
    NamedKey::F21,
    NamedKey::F22,
    NamedKey::F23,
    NamedKey::F24,
];

fn named(key: &WinitKey) -> Option<Key> {
    Some(match key {
        WinitKey::Named(NamedKey::Tab) => Key::Tab,
        WinitKey::Named(NamedKey::Enter) => Key::Enter,
        WinitKey::Named(NamedKey::Space) => Key::Space,
        WinitKey::Named(NamedKey::Escape) => Key::Escape,
        WinitKey::Named(NamedKey::ArrowUp) => Key::ArrowUp,
        WinitKey::Named(NamedKey::ArrowDown) => Key::ArrowDown,
        WinitKey::Named(NamedKey::ArrowLeft) => Key::ArrowLeft,
        WinitKey::Named(NamedKey::ArrowRight) => Key::ArrowRight,
        WinitKey::Named(NamedKey::PageUp) => Key::PageUp,
        WinitKey::Named(NamedKey::PageDown) => Key::PageDown,
        WinitKey::Named(NamedKey::Home) => Key::Home,
        WinitKey::Named(NamedKey::End) => Key::End,
        WinitKey::Named(NamedKey::Backspace) => Key::Backspace,
        WinitKey::Named(NamedKey::Delete) => Key::Delete,
        WinitKey::Named(NamedKey::ContextMenu) => Key::ContextMenu,
        WinitKey::Named(function) => {
            Key::F(1 + FUNCTION_KEYS.iter().position(|f| f == function)? as u8)
        }
        _ => return None,
    })
}

/// The modifier of shortcuts: Command on macOS, Ctrl elsewhere.
const COMMAND: ModifiersState = if cfg!(target_os = "macos") {
    ModifiersState::SUPER
} else {
    ModifiersState::CONTROL
};

/// Whether the modifier of shortcuts is held.
fn command_held(modifiers: ModifiersState) -> bool {
    modifiers.intersects(COMMAND)
}

/// Keys of a focused code editor that are not text editing.
fn editor_command(key: &WinitKey, modifiers: ModifiersState) -> Option<EditorCommand> {
    let command = command_held(modifiers);
    match key {
        WinitKey::Named(NamedKey::F3) if modifiers.shift_key() => Some(EditorCommand::FindPrevious),
        WinitKey::Named(NamedKey::F3) => Some(EditorCommand::FindNext),
        WinitKey::Named(NamedKey::ArrowUp) if command && modifiers.alt_key() => {
            Some(EditorCommand::AddCursorAbove)
        }
        WinitKey::Named(NamedKey::ArrowDown) if command && modifiers.alt_key() => {
            Some(EditorCommand::AddCursorBelow)
        }
        WinitKey::Character(character) if command && !modifiers.alt_key() => {
            match character.to_lowercase().as_str() {
                "f" => Some(EditorCommand::Find),
                "h" => Some(EditorCommand::Replace),
                "d" => Some(EditorCommand::SelectNextOccurrence),
                "b" => Some(EditorCommand::ToggleBold),
                "i" => Some(EditorCommand::ToggleItalic),
                "u" => Some(EditorCommand::ToggleUnderline),
                "e" => Some(EditorCommand::ToggleCode),
                "x" if modifiers.shift_key() => Some(EditorCommand::ToggleStrikethrough),
                _ => None,
            }
        }
        _ => None,
    }
}

/// What a pressed key means. `text` is what the key would type, `editing`
/// whether a text field has the focus, and `composing` whether an input
/// method is composing, which then owns all keys but Escape and Tab.
fn pressed(
    key: &WinitKey,
    text: Option<&str>,
    modifiers: ModifiersState,
    repeat: bool,
    editing: bool,
    composing: bool,
) -> Option<Command> {
    let command = command_held(modifiers);
    let shift = modifiers.shift_key();
    // The IME owns character and navigation keys until it commits/cancels.
    if composing && !matches!(key, WinitKey::Named(NamedKey::Escape | NamedKey::Tab)) {
        return None;
    }
    let shortcut = match key {
        WinitKey::Character(character) if command && !modifiers.alt_key() => {
            Some(character.to_lowercase())
        }
        _ => None,
    };
    // Selecting and copying work on read-only text too, which takes no input.
    match shortcut.as_deref() {
        Some("a") => return Some(Command::Input(Event::Text(TextEdit::SelectAll))),
        Some("c") => return Some(Command::Copy),
        _ => {}
    }
    if editing {
        if let Some(letter) = shortcut {
            return Some(match letter.as_str() {
                "x" => Command::Cut,
                "v" => Command::Paste,
                "z" if shift => Command::Input(Event::Text(TextEdit::Redo)),
                "z" => Command::Input(Event::Text(TextEdit::Undo)),
                "y" => Command::Input(Event::Text(TextEdit::Redo)),
                _ => return None,
            });
        }
        let word = if cfg!(target_os = "macos") {
            modifiers.alt_key()
        } else {
            modifiers.control_key()
        };
        if word && let Some(key) = named(key) {
            let edit = match key {
                Key::ArrowLeft => TextEdit::Move {
                    direction: TextMove::Left,
                    select: shift,
                    word: true,
                },
                Key::ArrowRight => TextEdit::Move {
                    direction: TextMove::Right,
                    select: shift,
                    word: true,
                },
                Key::Backspace => TextEdit::Backspace { word: true },
                Key::Delete => TextEdit::Delete { word: true },
                Key::Home if !cfg!(target_os = "macos") => TextEdit::Move {
                    direction: TextMove::DocumentStart,
                    select: shift,
                    word: false,
                },
                Key::End if !cfg!(target_os = "macos") => TextEdit::Move {
                    direction: TextMove::DocumentEnd,
                    select: shift,
                    word: false,
                },
                _ => {
                    return Some(Command::Input(Event::KeyDown {
                        key,
                        modifiers: modifiers_of(modifiers),
                        repeat,
                    }));
                }
            };
            return Some(Command::Input(Event::Text(edit)));
        }
    }
    // Outside a text field a grid or a custom widget still hears what is typed.
    // There Space stays a key, which activates, and Alt is left to menus.
    let types = editing
        || (!matches!(key, WinitKey::Named(NamedKey::Space))
            && (!modifiers.alt_key() || modifiers.control_key()));
    // Ctrl+Alt is AltGr on Windows/Linux and may produce printable text.
    if types
        && (!command || modifiers.alt_key())
        && !modifiers.super_key()
        && let Some(text) =
            text.filter(|text| !text.is_empty() && text.chars().all(|ch| !ch.is_control()))
    {
        return Some(Command::Input(Event::Text(TextEdit::Insert(text.into()))));
    }
    named(key).map(|key| {
        Command::Input(Event::KeyDown {
            key,
            modifiers: modifiers_of(modifiers),
            repeat,
        })
    })
}

// The clipboard is opened on first use and kept for the life of the
// application, which also keeps X11 clipboard data alive after a copy.
trait ClipboardAccess {
    /// The text on the clipboard, `None` when it holds none (empty, or only an
    /// image or files), and an error when the clipboard could not be read.
    fn read(&mut self) -> Result<Option<String>, ()>;
    fn write(&mut self, text: &str) -> Result<(), ()>;
    /// Empties the clipboard.
    fn clear(&mut self) -> Result<(), ()>;
}

/// The system clipboard, and what this application last put on it. The text
/// that went with our private bytes is kept so that we can tell whether the
/// clipboard is still ours: if something else has copied since, the text has
/// changed and the bytes are stale.
#[derive(Default)]
pub(crate) struct HostClipboard {
    system: Option<arboard::Clipboard>,
    owned: Option<Owned>,
}

/// Puts the text form of `clip` on the clipboard. A clip of private bytes
/// alone empties it, as the bytes come back only while the text there is the
/// one they were copied with: none.
fn copy_text(clipboard: &mut impl ClipboardAccess, clip: &Clip) {
    let written = if !clip.text.is_empty() {
        clipboard.write(&clip.text)
    } else if clip.custom.is_some() {
        clipboard.clear()
    } else {
        Ok(())
    };
    if written.is_err() {
        tracing::warn!("text not copied to the clipboard");
    }
}

/// What a copy put on the system clipboard, to know it by, and the private
/// bytes that went with it.
#[derive(Debug, PartialEq)]
struct Owned {
    text: String,
    /// The size of the image that went up instead of the text.
    image: Option<(u32, u32)>,
    format: String,
    bytes: Vec<u8>,
}

/// The size of the image of `clip`, when it has pixels to put up.
fn image_size(clip: &Clip) -> Option<(u32, u32)> {
    #[cfg(feature = "images")]
    let size = clip
        .image
        .as_ref()
        .and_then(Image::pixels)
        .map(|(width, height, _)| (width, height));
    #[cfg(not(feature = "images"))]
    let size = {
        let _ = clip;
        None
    };
    size
}

/// What `clip` keeps for this application beside what others can read.
fn owned_by(clip: &Clip) -> Option<Owned> {
    let (format, bytes) = clip.custom.as_ref()?;
    let image = image_size(clip);
    Some(Owned {
        // No text goes on the clipboard when an image does.
        text: match image {
            Some(_) => String::new(),
            None => clip.text.clone(),
        },
        image,
        format: format.clone(),
        bytes: bytes.clone(),
    })
}

/// The private bytes of `owned` and their format, while the clipboard still
/// holds what they were copied with: the text, or with none the picture, known
/// by its size alone as platforms may change its pixels, and no `files`.
fn still_ours(
    owned: Option<&Owned>,
    text: &str,
    image: Option<(u32, u32)>,
    files: bool,
) -> Option<(String, Vec<u8>)> {
    owned
        .filter(|owned| owned.text == text && (!text.is_empty() || owned.image == image && !files))
        .map(|owned| (owned.format.clone(), owned.bytes.clone()))
}

impl HostClipboard {
    fn system(&mut self) -> Result<&mut arboard::Clipboard, ()> {
        if self.system.is_none() {
            self.system = Some(arboard::Clipboard::new().map_err(|_| ())?);
        }
        self.system.as_mut().ok_or(())
    }

    /// Puts a copy on the clipboard. An image and text cannot go on together
    /// through this platform layer, so an image wins; anything private stays
    /// here, beside the text that identifies it.
    pub(crate) fn write_clip(&mut self, clip: Clip) {
        self.owned = owned_by(&clip);
        #[cfg(feature = "images")]
        if let Some((width, height, pixels)) = clip.image.as_ref().and_then(Image::pixels) {
            let straight = straight_rgba(pixels);
            if let Ok(system) = self.system() {
                let image = arboard::ImageData {
                    width: width as usize,
                    height: height as usize,
                    bytes: straight.into(),
                };
                if let Err(error) = system.set_image(image) {
                    tracing::warn!("image not copied to the clipboard: {error}");
                }
            }
            return;
        }
        copy_text(self, &clip);
    }

    /// What is on the clipboard now. Private bytes come back only while the
    /// text beside them is still the one they were copied with.
    pub(crate) fn read_clip(&mut self) -> Clip {
        let text = self.read().ok().flatten().unwrap_or_default();
        let mut clip = Clip::text(text.clone());
        #[cfg(feature = "images")]
        if let Ok(system) = self.system()
            && let Ok(image) = system.get_image()
            && let Some(image) = Image::from_rgba8(
                image.width as u32,
                image.height as u32,
                image.bytes.into_owned(),
            )
        {
            clip.image = Some(image);
        }
        // Copied files have neither a text nor a picture to be told by.
        let files = text.is_empty()
            && self.owned.is_some()
            && self
                .system()
                .is_ok_and(|system| system.get().file_list().is_ok_and(|list| !list.is_empty()));
        clip.custom = still_ours(self.owned.as_ref(), &text, image_size(&clip), files);
        clip
    }
}

/// Undoes the premultiplication scenes carry, which is what the platform
/// clipboards and icons want.
pub(crate) fn straight_rgba(premultiplied: &[u8]) -> Vec<u8> {
    let mut straight = Vec::with_capacity(premultiplied.len());
    for pixel in premultiplied.as_chunks::<4>().0 {
        let alpha = pixel[3];
        for channel in &pixel[..3] {
            straight.push(if alpha == 0 {
                0
            } else {
                ((u32::from(*channel) * 255 + u32::from(alpha) / 2) / u32::from(alpha)).min(255)
                    as u8
            });
        }
        straight.push(alpha);
    }
    straight
}

impl ClipboardAccess for HostClipboard {
    fn read(&mut self) -> Result<Option<String>, ()> {
        match self.system()?.get_text() {
            Ok(text) => Ok(Some(text)),
            Err(arboard::Error::ContentNotAvailable) => Ok(None),
            Err(_) => Err(()),
        }
    }
    fn write(&mut self, text: &str) -> Result<(), ()> {
        self.system()?.set_text(text).map_err(|_| ())
    }
    fn clear(&mut self) -> Result<(), ()> {
        self.system()?.clear().map_err(|_| ())
    }
}

/// Hands the window an event, and records it for the inspector if there is a
/// recorder.
pub(crate) fn deliver(
    context: &mut Context,
    recorder: Option<&mut Recorder>,
    event: Event,
) -> bool {
    let Some(recorder) = recorder else {
        return context.event(event);
    };
    // Told before it is delivered, which may move the focus.
    let description = describe(context, &event);
    let handled = context.event(event);
    recorder.event(context.stats().frame, description, handled);
    handled
}

/// An event as the inspector keeps it: all of it, but for what is typed into a
/// password field.
fn describe(context: &Context, event: &Event) -> String {
    let typed = match event {
        Event::Text(_) => true,
        Event::Shortcut(shortcut) => matches!(
            shortcut.key,
            ShortcutKey::Character(_) | ShortcutKey::Named(Key::Space)
        ),
        Event::KeyDown { key, .. } | Event::KeyUp(key) => *key == Key::Space,
        _ => false,
    };
    let secret = typed
        && context
            .focused()
            .and_then(|id| context.node(id))
            .is_some_and(|node| node.semantics.role == Role::PasswordInput);
    if secret {
        "typed in a password field".into()
    } else {
        format!("{event:?}")
    }
}

fn execute(
    context: &mut Context,
    recorder: Option<&mut Recorder>,
    clipboard: &mut impl ClipboardAccess,
    command: Command,
) -> bool {
    match command {
        Command::Input(event) => deliver(context, recorder, event),
        Command::Copy | Command::Cut => {
            // Multi-line editors keep their text in an app-owned document: the
            // copy is an operation the application applies, and puts on the
            // clipboard through `Effects::copy`.
            if context.request_clipboard(matches!(command, Command::Cut)) {
                return true;
            }
            let Some(selected) = context.selected_text().filter(|text| !text.is_empty()) else {
                return false;
            };
            if clipboard.write(selected).is_err() {
                tracing::warn!("selection not copied to the clipboard");
                return false;
            }
            matches!(command, Command::Cut)
                && deliver(
                    context,
                    recorder,
                    Event::Text(TextEdit::Insert(String::new())),
                )
        }
        Command::Paste => match clipboard.read() {
            // Pasting nothing would delete the selection.
            Ok(Some(text)) if !text.is_empty() => {
                deliver(context, recorder, Event::Text(TextEdit::Paste(text)))
            }
            Ok(_) => false,
            Err(()) => {
                tracing::warn!("text not pasted from the clipboard");
                false
            }
        },
    }
}

/// What a zoom key asks for: `Some(Some(true))` for Ctrl (Command on macOS)
/// with `=` or `+`, `Some(Some(false))` with `-`, `Some(None)` with `0` to go
/// back to 100%, and `None` for any other key. Alt must not be held, so
/// `AltGr` layouts keep their characters.
fn zoom_key(key: &WinitKey, modifiers: ModifiersState) -> Option<Option<bool>> {
    if !command_held(modifiers) || modifiers.alt_key() {
        return None;
    }
    match key {
        WinitKey::Character(text) => match text.as_str() {
            "=" | "+" => Some(Some(true)),
            "-" => Some(Some(false)),
            "0" => Some(None),
            _ => None,
        },
        _ => None,
    }
}

/// A key the host answers itself before the window hears of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HostChord {
    ContextMenu,
    Inspector,
}

fn host_chord(key: &WinitKey, modifiers: ModifiersState) -> Option<HostChord> {
    match key {
        WinitKey::Named(NamedKey::F10) if modifiers == ModifiersState::SHIFT => {
            Some(HostChord::ContextMenu)
        }
        WinitKey::Named(NamedKey::F12) if modifiers.is_empty() => Some(HostChord::Inspector),
        _ => None,
    }
}

/// The key codes of the letters and digits, in the order of `LATIN`.
const LATIN_CODES: [KeyCode; 36] = {
    use KeyCode::*;
    [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO,
        KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ, Digit0, Digit1, Digit2,
        Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    ]
};
const LATIN: &str = "abcdefghijklmnopqrstuvwxyz0123456789";

/// The key a shortcut means on a layout that types no Latin letters, as
/// Cyrillic and Greek ones do: while the shortcut modifier is held, what a US
/// keyboard has where a key types something outside ASCII. With Alt the key is
/// left as it is, since `AltGr` types such characters.
fn latin_key(key: &WinitKey, physical: PhysicalKey, modifiers: ModifiersState) -> WinitKey {
    let foreign = matches!(key, WinitKey::Character(text) if !text.is_ascii());
    if foreign
        && command_held(modifiers)
        && !modifiers.alt_key()
        && let PhysicalKey::Code(code) = physical
        && let Some(at) = LATIN_CODES.iter().position(|latin| *latin == code)
    {
        return WinitKey::Character(LATIN[at..=at].into());
    }
    key.clone()
}

/// The shortcut a press of `key` stands for, if it can be one.
fn shortcut_of(key: &WinitKey, modifiers: ModifiersState) -> Option<Event> {
    let key = match key {
        WinitKey::Character(text) if text.chars().count() == 1 => {
            ShortcutKey::Character(text.chars().next()?.to_ascii_lowercase())
        }
        key => ShortcutKey::Named(named(key)?),
    };
    Some(Event::Shortcut(glassmere_core::Shortcut {
        key,
        control: modifiers.control_key(),
        alt: modifiers.alt_key(),
        shift: modifiers.shift_key(),
        super_key: modifiers.super_key(),
    }))
}

/// Whether a press of `key` comes ahead of what the input before it leads to,
/// which decides what the key means.
fn waits(context: &Context, key: &WinitKey) -> bool {
    context.event_waits(&match named(key) {
        Some(key) => Event::KeyDown {
            key,
            modifiers: modifiers_of(ModifiersState::empty()),
            repeat: false,
        },
        None => Event::Text(TextEdit::Insert(String::new())),
    })
}

/// Whether a press is the repeat of a key whose first press a command took.
fn repeats_a_command(held: &mut Option<PhysicalKey>, key: PhysicalKey, repeat: bool) -> bool {
    if !repeat {
        *held = None;
    }
    *held == Some(key)
}

impl Application {
    pub(super) fn keyboard(&mut self, event: KeyEvent) {
        self.sync_clock();
        if event.state == ElementState::Pressed && !event.repeat {
            self.turn_while(|context| waits(context, &event.logical_key));
        }
        let chord = (event.state == ElementState::Pressed && !event.repeat)
            .then(|| host_chord(&event.logical_key, self.modifiers))
            .flatten();
        if chord == Some(HostChord::ContextMenu) {
            self.input(Event::KeyDown {
                key: Key::ContextMenu,
                modifiers: self.held(),
                repeat: false,
            });
            return;
        }
        if self.options.devtools && chord == Some(HostChord::Inspector) {
            self.inspector_requested = true;
            return;
        }
        let latin = latin_key(&event.logical_key, event.physical_key, self.modifiers);
        // A command answers once however long its keys are held, so its repeats
        // must not run what a widget has on the same keys.
        if event.state == ElementState::Pressed
            && repeats_a_command(&mut self.shortcut_held, event.physical_key, event.repeat)
        {
            return;
        }
        if event.state == ElementState::Pressed && !event.repeat && !self.context.composing_text() {
            // The layout's own character first: a command may be bound to it.
            let own = shortcut_of(&event.logical_key, self.modifiers);
            let fallback = (latin != event.logical_key)
                .then(|| shortcut_of(&latin, self.modifiers))
                .flatten();
            if own.into_iter().chain(fallback).any(|shortcut| {
                deliver(
                    &mut self.context,
                    self.options.devtools.then_some(&mut self.recorder),
                    shortcut,
                )
            }) {
                self.shortcut_held = Some(event.physical_key);
                self.request_redraw();
                return;
            }
        }
        if self.options.zoom_keys
            && event.state == ElementState::Pressed
            && !self.context.composing_text()
            && let Some(zoom) = zoom_key(&latin, self.modifiers)
        {
            let now = self.context.zoom();
            let next = match zoom {
                Some(bigger) => glassmere_core::zoom_step(now, bigger),
                None => 1.0,
            };
            if self.context.set_zoom(next) {
                self.request_redraw();
            }
            return;
        }
        let editor = (event.state == ElementState::Pressed
            && self.context.editor_focused()
            && !self.context.composing_text())
        .then(|| editor_command(&latin, self.modifiers))
        .flatten();
        let command = if let Some(editor) = editor {
            Some(Command::Input(Event::Editor(editor)))
        } else if event.state == ElementState::Pressed {
            pressed(
                &latin,
                event.text.as_deref(),
                self.modifiers,
                event.repeat,
                self.context.accepts_text(),
                self.context.composing_text(),
            )
        } else {
            named(&event.logical_key).map(|key| Command::Input(Event::KeyUp(key)))
        };
        if let Some(command) = command
            && execute(
                &mut self.context,
                self.options.devtools.then_some(&mut self.recorder),
                &mut *self.clipboard.borrow_mut(),
                command,
            )
        {
            self.request_redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn function_keys_are_numbered_and_f2_is_function_key_2() {
        let function = |key| named(&WinitKey::Named(key));
        assert_eq!(function(NamedKey::F1), Some(Key::F(1)));
        assert_eq!(function(NamedKey::F2), Some(Key::F(2)));
        assert_eq!(function(NamedKey::F12), Some(Key::F(12)));
        assert_eq!(function(NamedKey::F24), Some(Key::F(24)));
        // Winit goes on to F35; the numbers above 24 name no key here.
        assert_eq!(function(NamedKey::F25), None);
    }

    #[test]
    fn the_shortcut_modifier_is_command_on_macos_and_ctrl_elsewhere() {
        let other = if cfg!(target_os = "macos") {
            ModifiersState::CONTROL
        } else {
            ModifiersState::SUPER
        };
        assert!(command_held(COMMAND));
        assert!(command_held(
            COMMAND | ModifiersState::SHIFT | ModifiersState::ALT
        ));
        assert!(!command_held(ModifiersState::empty()));
        assert!(!command_held(other | ModifiersState::SHIFT));
    }

    #[test]
    fn zoom_keys_need_the_primary_modifier_and_no_alt() {
        let primary = COMMAND;
        let key = |text: &str| WinitKey::Character(text.into());
        assert_eq!(zoom_key(&key("="), primary), Some(Some(true)));
        assert_eq!(
            zoom_key(&key("+"), primary | ModifiersState::SHIFT),
            Some(Some(true))
        );
        assert_eq!(zoom_key(&key("-"), primary), Some(Some(false)));
        assert_eq!(zoom_key(&key("0"), primary), Some(None));
        assert_eq!(zoom_key(&key("1"), primary), None);
        assert_eq!(zoom_key(&key("="), ModifiersState::empty()), None);
        assert_eq!(zoom_key(&key("="), primary | ModifiersState::ALT), None);
    }
    use glassmere_core::{
        Action, App, AppDriver, CodeEditorOptions, Effects, MonospaceMeasurer, RichDocument,
        RichEditorOptions, RichOp, TextDocument, TextInput, TextOp, Ui,
    };
    use glassmere_scene::Size;

    #[derive(Default)]
    struct Clipboard {
        text: String,
        fail: bool,
        writes: usize,
    }
    impl ClipboardAccess for Clipboard {
        fn read(&mut self) -> Result<Option<String>, ()> {
            if self.fail {
                Err(())
            } else {
                Ok((!self.text.is_empty()).then(|| self.text.clone()))
            }
        }
        fn write(&mut self, text: &str) -> Result<(), ()> {
            if self.fail {
                return Err(());
            }
            self.text = text.into();
            self.writes += 1;
            Ok(())
        }
        fn clear(&mut self) -> Result<(), ()> {
            self.text.clear();
            Ok(())
        }
    }
    /// The one text field of the tests; its value is what `update` stored.
    struct Field {
        value: String,
    }

    impl App for Field {
        type Message = String;

        fn update(&mut self, value: String, _effects: &mut Effects<'_, String>) {
            self.value = value;
        }

        fn view(&self, ui: &mut Ui<'_, String>) {
            ui.keyed("input", |ui| {
                ui.text_input("Name", &self.value, |value| value)
            });
        }
    }

    fn frame(context: &mut Context, field: &mut Field) {
        AppDriver::new(|| true).frame(
            field,
            context,
            Size::new(400.0, 200.0),
            &mut MonospaceMeasurer,
        );
    }

    #[test]
    fn a_clipboard_that_fails_is_logged_for_copy_cut_and_paste() {
        let mut context = Context::new();
        let mut field = Field {
            value: "text".into(),
        };
        frame(&mut context, &mut field);
        context.action(context.find(&["input"]).unwrap(), Action::Focus);
        context.event(Event::Text(TextEdit::SelectAll));
        let mut clipboard = Clipboard {
            fail: true,
            ..Clipboard::default()
        };
        let events = crate::collected::events(|| {
            assert!(!execute(&mut context, None, &mut clipboard, Command::Copy));
            assert!(!execute(&mut context, None, &mut clipboard, Command::Cut));
            assert!(!execute(&mut context, None, &mut clipboard, Command::Paste));
        });
        let messages: Vec<_> = events.iter().map(|(_, message)| message.as_str()).collect();
        assert_eq!(
            messages,
            [
                "selection not copied to the clipboard",
                "selection not copied to the clipboard",
                "text not pasted from the clipboard",
            ]
        );
        assert!(events.iter().all(|(level, _)| level == "WARN"));
    }

    /// A rich editor and a read-only code editor, as the rich text example
    /// lays them out: both keep their text in a document the application owns.
    struct Editors {
        rich: RichDocument,
        code: TextDocument,
    }

    #[derive(Clone)]
    enum Edited {
        Rich(RichOp),
        Code(TextOp),
    }

    impl App for Editors {
        type Message = Edited;

        fn update(&mut self, message: Edited, effects: &mut Effects<'_, Edited>) {
            match message {
                Edited::Rich(op) => self.rich.apply_with(op, effects),
                Edited::Code(op) => self.code.apply_with(op, effects),
            }
        }

        fn view(&self, ui: &mut Ui<'_, Edited>) {
            ui.rich_editor(
                &self.rich,
                RichEditorOptions {
                    label: "Rich".into(),
                    ..RichEditorOptions::default()
                },
                Edited::Rich,
            );
            ui.code_editor(
                &self.code,
                CodeEditorOptions {
                    label: "Code".into(),
                    read_only: true,
                    ..CodeEditorOptions::default()
                },
                Edited::Code,
            );
        }
    }

    /// What `a_copy_or_cut_key_...` presses: the key as the host maps it and
    /// executes it, then the frame that lets the application answer.
    struct Keys {
        app: Editors,
        driver: AppDriver<Edited>,
        context: Context,
        clipboard: Clipboard,
    }

    impl Keys {
        fn frame(&mut self) {
            self.driver.frame(
                &mut self.app,
                &mut self.context,
                Size::new(600.0, 600.0),
                &mut MonospaceMeasurer,
            );
        }

        fn focus(&mut self, label: &str) {
            let editor = self
                .context
                .snapshots()
                .into_iter()
                .find(|node| node.semantics.label == label)
                .unwrap_or_else(|| panic!("no node labelled {label:?}"))
                .id;
            self.context.action(editor, Action::Focus);
            self.frame();
        }

        /// Presses the shortcut modifier with `letter`, and returns the text
        /// that reached the system clipboard, whichever way.
        fn chord(&mut self, letter: &str) -> Option<String> {
            let command = pressed(
                &WinitKey::Character(letter.into()),
                Some(letter),
                COMMAND,
                false,
                self.context.accepts_text(),
                false,
            );
            if let Some(command) = command {
                execute(&mut self.context, None, &mut self.clipboard, command);
            }
            self.frame();
            self.context
                .take_clip()
                .map(|clip| clip.text)
                .or_else(|| (self.clipboard.writes > 0).then(|| self.clipboard.text.clone()))
        }
    }

    fn keys() -> Keys {
        let mut keys = Keys {
            app: Editors {
                rich: RichDocument::from_markdown("# Notes\n\nsome *rich* text"),
                code: TextDocument::from_text("# Notes\n\nsome *rich* text"),
            },
            driver: AppDriver::new(|| true),
            context: Context::new(),
            clipboard: Clipboard::default(),
        };
        keys.frame();
        keys.frame();
        keys
    }

    #[test]
    fn copy_and_cut_keys_reach_the_clipboard_of_an_editor_that_keeps_its_text_in_a_document() {
        let mut keys = keys();
        let text = keys.app.rich.plain_text();
        assert!(text.starts_with("Notes"));
        keys.focus("Rich");
        assert_eq!(keys.chord("a"), None, "selecting copies nothing");
        assert_eq!(keys.chord("c").as_deref(), Some(text.as_str()));
        assert_eq!(keys.app.rich.plain_text(), text, "a copy leaves it");
        assert_eq!(keys.chord("x").as_deref(), Some(text.as_str()));
        assert_eq!(keys.app.rich.plain_text(), "", "a cut takes it");
    }

    #[test]
    fn a_read_only_editor_is_copied_by_the_key_and_never_cut() {
        let mut keys = keys();
        let text = keys.app.code.text();
        keys.focus("Code");
        keys.chord("a");
        assert_eq!(keys.chord("c").as_deref(), Some(text.as_str()));
        // Nothing here accepts text, so the cut key is not a cut.
        assert_eq!(keys.chord("x"), None);
        assert_eq!(keys.app.code.text(), text);
    }

    /// A field that is submitted, a button after it, and a command on a plain
    /// letter.
    #[derive(Default)]
    struct Form {
        code: String,
        done: Vec<String>,
    }

    #[derive(Clone)]
    enum Filled {
        Code(String),
        Send,
        Delete,
    }

    impl App for Form {
        type Message = Filled;

        fn update(&mut self, message: Filled, _effects: &mut Effects<'_, Filled>) {
            match message {
                Filled::Code(code) => self.code = code,
                Filled::Send => self.done.push(std::mem::take(&mut self.code)),
                Filled::Delete => self.done.push("delete".into()),
            }
        }

        fn view(&self, ui: &mut Ui<'_, Filled>) {
            ui.keyed("code", |ui| {
                let code = TextInput::new("Code").on_submit(Filled::Send);
                ui.text_input(code, &self.code, Filled::Code)
            });
            let letter = glassmere_core::Shortcut {
                key: ShortcutKey::Character('x'),
                control: false,
                alt: false,
                shift: false,
                super_key: false,
            };
            let delete = glassmere_core::Command::new("Delete", Some(letter));
            ui.command_button(&delete, Filled::Delete);
        }
    }

    /// Presses the keys one after another before any frame is drawn, as
    /// `Application::keyboard` does. An uppercase letter is typed, or pressed
    /// with the shortcut modifier after a `^`.
    fn pressed_at_once(keys: &str) -> (Form, Clipboard) {
        let mut form = Form::default();
        let (mut context, mut clipboard) = (Context::new(), Clipboard::default());
        let mut driver = AppDriver::new(|| true);
        let mut turn = |context: &mut Context| {
            let size = Size::new(400.0, 200.0);
            driver.frame(&mut form, context, size, &mut MonospaceMeasurer);
        };
        turn(&mut context);
        context.action(context.find(&["code"]).unwrap(), Action::Focus);
        turn(&mut context);
        let mut modifiers = ModifiersState::empty();
        for key in keys.chars() {
            let key = match key {
                '^' => {
                    modifiers = COMMAND;
                    continue;
                }
                '⏎' => WinitKey::Named(NamedKey::Enter),
                '⇥' => WinitKey::Named(NamedKey::Tab),
                letter => WinitKey::Character(letter.to_string().into()),
            };
            while waits(&context, &key) {
                turn(&mut context);
            }
            let taken = shortcut_of(&key, modifiers).is_some_and(|event| context.event(event));
            let text = key.to_text();
            let accepts = context.accepts_text();
            if !taken && let Some(command) = pressed(&key, text, modifiers, false, accepts, false) {
                execute(&mut context, None, &mut clipboard, command);
            }
            modifiers = ModifiersState::empty();
        }
        turn(&mut context);
        turn(&mut context);
        (form, clipboard)
    }

    #[test]
    fn a_key_means_what_it_does_once_the_input_before_it_was_taken() {
        // On the button the letter is a command's; in the field it is text.
        assert_eq!(pressed_at_once("A⏎⇥x").0.done, ["A", "delete"]);
        assert_eq!(pressed_at_once("A⏎x⏎").0.done, ["A", "x"]);
        // What is cut was selected after Enter emptied the field.
        let (form, clipboard) = pressed_at_once("A⏎B^a^x");
        assert_eq!((form.code.as_str(), clipboard.text.as_str()), ("", "B"));
    }

    #[test]
    fn a_clipboard_with_no_text_is_not_logged_on_paste() {
        let mut context = Context::new();
        let mut field = Field {
            value: "text".into(),
        };
        frame(&mut context, &mut field);
        context.action(context.find(&["input"]).unwrap(), Action::Focus);
        context.event(Event::Text(TextEdit::SelectAll));
        let mut clipboard = Clipboard::default();
        let events = crate::collected::events(|| {
            assert!(!execute(&mut context, None, &mut clipboard, Command::Paste));
        });
        assert_eq!(events, []);
        assert_eq!(context.selected_text(), Some("text"));
    }

    #[test]
    fn clipboard_cut_is_transactional_and_paste_is_single_undoable_edit() {
        let mut context = Context::new();
        let mut field = Field {
            value: "日本語".into(),
        };
        frame(&mut context, &mut field);
        context.action(context.find(&["input"]).unwrap(), Action::Focus);
        context.event(Event::Text(TextEdit::SelectAll));
        let mut clipboard = Clipboard {
            fail: true,
            ..Clipboard::default()
        };
        assert!(!execute(&mut context, None, &mut clipboard, Command::Cut));
        assert_eq!(context.selected_text(), Some("日本語"));
        clipboard.fail = false;
        assert!(execute(&mut context, None, &mut clipboard, Command::Cut));
        frame(&mut context, &mut field);
        assert!(field.value.is_empty());
        assert_eq!(clipboard.text, "日本語");
        clipboard.text = "two\nlines".into();
        assert!(execute(&mut context, None, &mut clipboard, Command::Paste));
        frame(&mut context, &mut field);
        assert_eq!(field.value, "two lines");
        context.event(Event::Text(TextEdit::Undo));
        frame(&mut context, &mut field);
        assert!(field.value.is_empty());
        assert!(!execute(&mut context, None, &mut clipboard, Command::Copy));
        assert_eq!(clipboard.writes, 1);
    }

    /// A code editor, which closes a bracket or a quote that is typed.
    struct Code(glassmere_core::TextDocument);

    impl App for Code {
        type Message = glassmere_core::TextOp;

        fn update(&mut self, op: glassmere_core::TextOp, _: &mut Effects<'_, Self::Message>) {
            self.0.apply(op);
        }

        fn view(&self, ui: &mut Ui<'_, Self::Message>) {
            ui.keyed("code", |ui| {
                ui.code_editor(
                    &self.0,
                    glassmere_core::CodeEditorOptions::default(),
                    |op| op,
                );
            });
        }
    }

    #[test]
    fn a_pasted_quote_is_not_closed_as_a_typed_one_is() {
        let mut context = Context::new();
        let mut code = Code(glassmere_core::TextDocument::from_text("a "));
        let run = |context: &mut Context, code: &mut Code| {
            AppDriver::new(|| true).frame(
                code,
                context,
                Size::new(400.0, 200.0),
                &mut MonospaceMeasurer,
            );
        };
        run(&mut context, &mut code);
        context.action(context.find(&["code", "$area"]).unwrap(), Action::Focus);
        code.0.set_selection(2, 2);
        let mut clipboard = Clipboard {
            text: "\"".into(),
            ..Clipboard::default()
        };
        assert!(execute(&mut context, None, &mut clipboard, Command::Paste));
        run(&mut context, &mut code);
        assert_eq!(code.0.text(), "a \"");
        // The same character typed gets its partner.
        context.event(Event::Text(TextEdit::Insert("\"".into())));
        run(&mut context, &mut code);
        assert_eq!(code.0.text(), "a \"\"\"");
    }

    struct Login;

    impl App for Login {
        type Message = String;

        fn update(&mut self, _: String, _: &mut Effects<'_, String>) {}

        fn view(&self, ui: &mut Ui<'_, String>) {
            ui.keyed("name", |ui| ui.text_input("Name", "", |value| value));
            ui.keyed("password", |ui| {
                let field = glassmere_core::TextInput::new("Password").password();
                ui.text_input(field, "", |value| value)
            });
        }
    }

    #[test]
    fn the_inspector_records_the_keyboard_but_not_what_is_typed_into_a_password() {
        let mut context = Context::new();
        AppDriver::new(|| true).frame(
            &mut Login,
            &mut context,
            Size::new(400.0, 200.0),
            &mut MonospaceMeasurer,
        );
        let mut recorder = Recorder::new(16);
        let mut clipboard = Clipboard {
            text: "hunter2".into(),
            ..Clipboard::default()
        };
        for field in ["name", "password"] {
            context.action(context.find(&[field]).unwrap(), Action::Focus);
            let typed = Command::Input(Event::Text(TextEdit::Insert("secret".into())));
            execute(&mut context, Some(&mut recorder), &mut clipboard, typed);
            execute(
                &mut context,
                Some(&mut recorder),
                &mut clipboard,
                Command::Paste,
            );
            let shortcut = Event::Shortcut(glassmere_core::Shortcut {
                key: ShortcutKey::Character('q'),
                control: false,
                alt: false,
                shift: false,
                super_key: false,
            });
            deliver(&mut context, Some(&mut recorder), shortcut);
        }
        let recorded: Vec<&str> = recorder
            .events()
            .iter()
            .map(|event| event.description.as_str())
            .collect();
        assert_eq!(recorded.len(), 6);
        for (plain, typed) in recorded[..3].iter().zip(["secret", "hunter2", "'q'"]) {
            assert!(plain.contains(typed), "{plain}");
        }
        assert_eq!(recorded[3..], ["typed in a password field"; 3]);
    }

    #[test]
    fn keyboard_shortcuts_altgr_and_ime_ownership_are_distinct() {
        let command = COMMAND;
        let character = WinitKey::Character("z".into());
        assert!(matches!(
            pressed(&character, Some("z"), command, false, true, false),
            Some(Command::Input(Event::Text(TextEdit::Undo)))
        ));
        assert!(matches!(
            pressed(
                &character,
                Some("z"),
                command | ModifiersState::SHIFT,
                false,
                true,
                false
            ),
            Some(Command::Input(Event::Text(TextEdit::Redo)))
        ));
        assert!(
            pressed(
                &character,
                Some("z"),
                ModifiersState::empty(),
                false,
                true,
                true
            )
            .is_none()
        );
        assert!(
            pressed(
                &WinitKey::Named(NamedKey::ArrowLeft),
                None,
                ModifiersState::empty(),
                false,
                true,
                true
            )
            .is_none()
        );
        assert!(matches!(
            pressed(
                &WinitKey::Named(NamedKey::Tab),
                None,
                ModifiersState::empty(),
                false,
                true,
                true
            ),
            Some(Command::Input(Event::KeyDown { key: Key::Tab, .. }))
        ));
        assert!(
            matches!(pressed(&WinitKey::Named(NamedKey::Space), Some(" "), ModifiersState::empty(), false, true, false), Some(Command::Input(Event::Text(TextEdit::Insert(text)))) if text == " ")
        );
        assert!(
            matches!(pressed(&WinitKey::Character("@".into()), Some("@"), ModifiersState::CONTROL | ModifiersState::ALT, false, true, false), Some(Command::Input(Event::Text(TextEdit::Insert(text)))) if text == "@")
        );
        assert!(pressed(&character, Some("z"), command, false, false, false).is_none());
    }

    #[test]
    fn a_key_press_carries_every_modifier_held() {
        let held = ModifiersState::CONTROL
            | ModifiersState::ALT
            | ModifiersState::SHIFT
            | ModifiersState::SUPER;
        let down = |modifiers| {
            let key = WinitKey::Named(NamedKey::ArrowUp);
            match pressed(&key, None, modifiers, false, false, false) {
                Some(Command::Input(Event::KeyDown { modifiers, .. })) => modifiers,
                _ => panic!("an arrow key is a key press"),
            }
        };
        let all = down(held);
        assert!(all.control && all.alt && all.shift && all.super_key);
        let alt = down(ModifiersState::ALT);
        assert!(alt.alt && !alt.control && !alt.shift && !alt.super_key);
    }

    #[test]
    fn text_that_takes_no_input_still_selects_copies_and_hears_typing() {
        let command = COMMAND;
        // `editing` is false: a selectable label, a read-only editor, a grid.
        let outside = |key: &str, modifiers| {
            let character = WinitKey::Character(key.into());
            pressed(&character, Some(key), modifiers, false, false, false)
        };
        assert!(matches!(outside("c", command), Some(Command::Copy)));
        assert!(matches!(
            outside("a", command),
            Some(Command::Input(Event::Text(TextEdit::SelectAll)))
        ));
        assert!(outside("x", command).is_none());
        assert!(outside("v", command).is_none());
        // A grid starts editing with what is typed into it.
        for (key, modifiers) in [
            ("q", ModifiersState::empty()),
            ("@", ModifiersState::CONTROL | ModifiersState::ALT),
        ] {
            assert!(matches!(
                outside(key, modifiers),
                Some(Command::Input(Event::Text(TextEdit::Insert(text)))) if text == key
            ));
        }
        // Space still activates, and Alt is left to menus.
        let space = WinitKey::Named(NamedKey::Space);
        assert!(matches!(
            pressed(
                &space,
                Some(" "),
                ModifiersState::empty(),
                false,
                false,
                false
            ),
            Some(Command::Input(Event::KeyDown {
                key: Key::Space,
                ..
            }))
        ));
        assert!(outside("f", ModifiersState::ALT).is_none());
    }

    #[test]
    fn premultiplied_pixels_are_made_straight_for_the_platform() {
        // Opaque pixels are what they were, and a clear one has no colour.
        assert_eq!(straight_rgba(&[255, 0, 0, 255]), [255, 0, 0, 255]);
        assert_eq!(straight_rgba(&[0, 0, 0, 0]), [0, 0, 0, 0]);
        assert_eq!(straight_rgba(&[10, 20, 30, 0]), [0, 0, 0, 0]);
        // Blue 64 out of alpha 128 is half of it, 128, straight.
        assert_eq!(straight_rgba(&[0, 0, 64, 128]), [0, 0, 128, 128]);
        // The division rounds, as 1 out of 2 is 127.5.
        assert_eq!(straight_rgba(&[1, 0, 0, 2]), [128, 0, 0, 2]);
        // A channel above its alpha cannot come from a premultiplied pixel
        // and stays within a byte.
        assert_eq!(straight_rgba(&[200, 0, 0, 100]), [255, 0, 0, 100]);
        // Pixels are taken one by one.
        assert_eq!(
            straight_rgba(&[255, 0, 0, 255, 0, 0, 64, 128]),
            [255, 0, 0, 255, 0, 0, 128, 128]
        );
    }

    #[test]
    fn private_bytes_come_back_only_while_the_text_beside_them_is_ours() {
        let clip = Clip::custom("app/shape", vec![7, 8]).with_text("Shape");
        let owned = owned_by(&clip);
        assert_eq!(
            still_ours(owned.as_ref(), "Shape", None, false),
            Some(("app/shape".to_owned(), vec![7, 8]))
        );
        // Something else copied since: its text is not ours.
        assert_eq!(
            still_ours(owned.as_ref(), "something else", None, false),
            None
        );
        assert_eq!(still_ours(owned.as_ref(), "Other", None, false), None);
        assert_eq!(still_ours(owned.as_ref(), "", None, false), None);
        // A copy with no private bytes keeps nothing, and replaces what was.
        assert_eq!(owned_by(&Clip::text("Shape")), None);
        assert_eq!(still_ours(None, "Shape", None, false), None);
    }

    fn character(text: &str) -> WinitKey {
        WinitKey::Character(text.into())
    }

    #[test]
    fn the_keys_of_a_code_editor_are_find_replace_cursors_and_formatting() {
        let command = COMMAND;
        let none = ModifiersState::empty();
        let (shift, alt) = (ModifiersState::SHIFT, ModifiersState::ALT);
        let f3 = WinitKey::Named(NamedKey::F3);
        assert_eq!(editor_command(&f3, none), Some(EditorCommand::FindNext));
        assert_eq!(
            editor_command(&f3, shift),
            Some(EditorCommand::FindPrevious)
        );
        let up = WinitKey::Named(NamedKey::ArrowUp);
        let down = WinitKey::Named(NamedKey::ArrowDown);
        assert_eq!(
            editor_command(&up, command | alt),
            Some(EditorCommand::AddCursorAbove)
        );
        assert_eq!(
            editor_command(&down, command | alt),
            Some(EditorCommand::AddCursorBelow)
        );
        // An arrow alone, or with only one of the two, moves the caret.
        assert_eq!(editor_command(&up, command), None);
        assert_eq!(editor_command(&up, alt), None);
        for (letter, expected) in [
            ("f", EditorCommand::Find),
            ("h", EditorCommand::Replace),
            ("d", EditorCommand::SelectNextOccurrence),
            ("b", EditorCommand::ToggleBold),
            ("i", EditorCommand::ToggleItalic),
            ("u", EditorCommand::ToggleUnderline),
            ("e", EditorCommand::ToggleCode),
        ] {
            assert_eq!(editor_command(&character(letter), command), Some(expected));
            // Shift makes the letter a capital, which is the same key.
            assert_eq!(
                editor_command(&character(&letter.to_uppercase()), command | shift),
                Some(expected)
            );
            // The letter alone types, and Alt makes it something else.
            assert_eq!(editor_command(&character(letter), none), None);
            assert_eq!(editor_command(&character(letter), command | alt), None);
        }
        assert_eq!(
            editor_command(&character("x"), command | shift),
            Some(EditorCommand::ToggleStrikethrough)
        );
        // Cut is the clipboard's and not an editor command.
        assert_eq!(editor_command(&character("x"), command), None);
        assert_eq!(editor_command(&character("q"), command), None);
    }

    /// The text edit a press of `key` with `modifiers` comes to in a text
    /// field, if it is one.
    fn edit_in_a_field(key: NamedKey, modifiers: ModifiersState) -> Option<TextEdit> {
        match pressed(&WinitKey::Named(key), None, modifiers, false, true, false) {
            Some(Command::Input(Event::Text(edit))) => Some(edit),
            _ => None,
        }
    }

    #[test]
    fn the_word_modifier_moves_and_deletes_by_the_word() {
        let word = if cfg!(target_os = "macos") {
            ModifiersState::ALT
        } else {
            ModifiersState::CONTROL
        };
        let shift = ModifiersState::SHIFT;
        assert!(matches!(
            edit_in_a_field(NamedKey::ArrowLeft, word),
            Some(TextEdit::Move {
                direction: TextMove::Left,
                select: false,
                word: true
            })
        ));
        assert!(matches!(
            edit_in_a_field(NamedKey::ArrowRight, word | shift),
            Some(TextEdit::Move {
                direction: TextMove::Right,
                select: true,
                word: true
            })
        ));
        assert!(matches!(
            edit_in_a_field(NamedKey::Backspace, word),
            Some(TextEdit::Backspace { word: true })
        ));
        assert!(matches!(
            edit_in_a_field(NamedKey::Delete, word),
            Some(TextEdit::Delete { word: true })
        ));
        // Without the modifier an arrow is a key for the widget, which moves
        // the caret by a character itself.
        for key in [NamedKey::ArrowLeft, NamedKey::Backspace, NamedKey::Delete] {
            assert!(edit_in_a_field(key, ModifiersState::empty()).is_none());
        }
        // Outside a field there is no word to move over.
        let outside = pressed(
            &WinitKey::Named(NamedKey::ArrowLeft),
            None,
            word,
            false,
            false,
            false,
        );
        assert!(matches!(
            outside,
            Some(Command::Input(Event::KeyDown {
                key: Key::ArrowLeft,
                ..
            }))
        ));
    }

    #[test]
    fn the_command_modifier_with_home_and_end_goes_to_the_ends_of_the_document() {
        let command = ModifiersState::CONTROL;
        if cfg!(target_os = "macos") {
            // Command+arrows are the platform's there; Control+Home is a key.
            assert!(edit_in_a_field(NamedKey::Home, command).is_none());
            return;
        }
        assert!(matches!(
            edit_in_a_field(NamedKey::Home, command),
            Some(TextEdit::Move {
                direction: TextMove::DocumentStart,
                select: false,
                word: false
            })
        ));
        assert!(matches!(
            edit_in_a_field(NamedKey::End, command | ModifiersState::SHIFT),
            Some(TextEdit::Move {
                direction: TextMove::DocumentEnd,
                select: true,
                word: false
            })
        ));
        // Another key with the word modifier reaches the widget as a key,
        // with the modifiers held.
        let up = WinitKey::Named(NamedKey::ArrowUp);
        assert!(matches!(
            pressed(&up, None, command, false, true, false),
            Some(Command::Input(Event::KeyDown {
                key: Key::ArrowUp,
                modifiers,
                ..
            })) if modifiers.control
        ));
    }

    #[test]
    fn a_text_field_takes_cut_paste_and_redo_by_their_letters() {
        let command = COMMAND;
        let in_a_field = |letter: &str, modifiers| {
            pressed(
                &character(letter),
                Some(letter),
                modifiers,
                false,
                true,
                false,
            )
        };
        assert!(matches!(in_a_field("x", command), Some(Command::Cut)));
        assert!(matches!(in_a_field("v", command), Some(Command::Paste)));
        assert!(matches!(
            in_a_field("y", command),
            Some(Command::Input(Event::Text(TextEdit::Redo)))
        ));
        assert!(matches!(
            in_a_field("a", command),
            Some(Command::Input(Event::Text(TextEdit::SelectAll)))
        ));
        assert!(matches!(in_a_field("c", command), Some(Command::Copy)));
        // A capital is the same shortcut.
        assert!(matches!(
            in_a_field("V", command | ModifiersState::SHIFT),
            Some(Command::Paste)
        ));
        // A letter that is no shortcut types nothing while the modifier is held.
        assert!(in_a_field("q", command).is_none());
    }

    #[test]
    fn the_super_key_and_control_characters_type_nothing() {
        let typed = |text: &str, modifiers| {
            matches!(
                pressed(&character(text), Some(text), modifiers, false, true, false),
                Some(Command::Input(Event::Text(TextEdit::Insert(_))))
            )
        };
        assert!(typed("q", ModifiersState::empty()));
        // Super is the platform's own and leaves the letter to it.
        assert!(!typed("q", ModifiersState::SUPER));
        // What the key sends for a control character is not text.
        assert!(!typed("\u{7f}", ModifiersState::empty()));
        assert!(!typed("a\nb", ModifiersState::empty()));
        assert!(!typed("", ModifiersState::empty()));
    }

    #[test]
    fn an_empty_text_on_the_clipboard_pastes_nothing_over_the_selection() {
        /// A clipboard that holds a text of no length.
        struct Empty;
        impl ClipboardAccess for Empty {
            fn read(&mut self) -> Result<Option<String>, ()> {
                Ok(Some(String::new()))
            }
            fn write(&mut self, _: &str) -> Result<(), ()> {
                Ok(())
            }
            fn clear(&mut self) -> Result<(), ()> {
                Ok(())
            }
        }
        let mut context = Context::new();
        let mut field = Field {
            value: "text".into(),
        };
        frame(&mut context, &mut field);
        context.action(context.find(&["input"]).unwrap(), Action::Focus);
        context.event(Event::Text(TextEdit::SelectAll));
        assert!(!execute(&mut context, None, &mut Empty, Command::Paste));
        assert_eq!(context.selected_text(), Some("text"));
    }

    #[test]
    fn only_the_exact_chords_are_the_hosts_and_others_reach_the_window() {
        let (none, shift) = (ModifiersState::empty(), ModifiersState::SHIFT);
        let f10 = WinitKey::Named(NamedKey::F10);
        let f12 = WinitKey::Named(NamedKey::F12);
        assert_eq!(host_chord(&f10, shift), Some(HostChord::ContextMenu));
        assert_eq!(host_chord(&f12, none), Some(HostChord::Inspector));
        assert_eq!(host_chord(&f10, none), None);
        for more in [
            ModifiersState::CONTROL,
            ModifiersState::ALT,
            ModifiersState::SUPER,
        ] {
            assert_eq!(host_chord(&f10, shift | more), None);
            assert_eq!(host_chord(&f12, more), None);
        }
        assert_eq!(host_chord(&f12, shift), None);
    }

    #[test]
    fn shortcuts_work_on_layouts_without_latin_letters_and_altgr_still_types() {
        let at = PhysicalKey::Code;
        let shift = ModifiersState::SHIFT;
        let latin = |text: &str, code, modifiers| latin_key(&character(text), at(code), modifiers);
        // Russian and Greek: the letter printed on a US keyboard's key.
        assert_eq!(latin("я", KeyCode::KeyZ, COMMAND), character("z"));
        assert_eq!(latin("С", KeyCode::KeyC, COMMAND | shift), character("c"));
        assert_eq!(latin("ω", KeyCode::KeyV, COMMAND), character("v"));
        // Slovak and French digit rows type letters, and Ctrl+0 zooms.
        assert_eq!(latin("à", KeyCode::Digit0, COMMAND), character("0"));
        // A Latin layout keeps its own letters: QWERTZ, AZERTY, Dvorak.
        assert_eq!(latin("z", KeyCode::KeyY, COMMAND), character("z"));
        // Without the modifier it is text, with Alt it is AltGr.
        assert_eq!(latin("я", KeyCode::KeyZ, shift), character("я"));
        let altgr = COMMAND | ModifiersState::ALT;
        assert_eq!(latin("€", KeyCode::KeyE, altgr), character("€"));
        // A key that is no letter or digit on a US keyboard stays.
        assert_eq!(latin("ü", KeyCode::BracketLeft, COMMAND), character("ü"));
    }

    #[test]
    fn private_bytes_without_a_text_come_back_after_a_copy_over_other_text() {
        let mut clipboard = Clipboard {
            text: "copied before".into(),
            ..Clipboard::default()
        };
        let clip = Clip::custom("app/shape", vec![7]);
        copy_text(&mut clipboard, &clip);
        let now = clipboard.read().unwrap().unwrap_or_default();
        assert_eq!(
            still_ours(owned_by(&clip).as_ref(), &now, None, false),
            Some(("app/shape".to_owned(), vec![7]))
        );
        // Nor have files.
        assert_eq!(still_ours(owned_by(&clip).as_ref(), "", None, true), None);
        // A picture another application copied has no text either.
        assert_eq!(
            still_ours(owned_by(&clip).as_ref(), "", Some((1, 1)), false),
            None
        );
    }

    #[test]
    #[cfg(feature = "images")]
    fn private_bytes_of_a_copy_that_put_an_image_up_come_back() {
        let image = Image::from_premultiplied(1, 1, vec![0, 0, 0, 255]).expect("a pixel");
        let clip = Clip::custom("app/shape", vec![7])
            .with_text("Shape")
            .with_image(image);
        // The image goes up and the text does not, so none is read back.
        let owned = owned_by(&clip);
        assert!(still_ours(owned.as_ref(), "", Some((1, 1)), false).is_some());
        // Another picture, or none, has been copied since.
        assert_eq!(still_ours(owned.as_ref(), "", Some((2, 1)), false), None);
        assert_eq!(still_ours(owned.as_ref(), "", None, false), None);
    }

    #[test]
    fn repeats_of_a_key_a_command_took_do_not_reach_the_widgets() {
        let (d, z) = (
            PhysicalKey::Code(KeyCode::KeyD),
            PhysicalKey::Code(KeyCode::KeyZ),
        );
        // The command took the press of D.
        let mut held = Some(d);
        assert!(repeats_a_command(&mut held, d, true));
        assert!(repeats_a_command(&mut held, d, true));
        assert!(!repeats_a_command(&mut held, z, true));
        // Pressed again, it is anyone's.
        assert!(!repeats_a_command(&mut held, d, false));
        assert!(!repeats_a_command(&mut held, d, true));
    }

    #[test]
    fn window_reactivation_restores_live_input_without_restarting_composition() {
        let mut context = Context::new();
        let mut field = Field {
            value: "Hello".into(),
        };
        let mut restore = None;
        frame(&mut context, &mut field);
        let id = context.find(&["input"]).unwrap();
        context.action(id, Action::Focus);
        context.event(Event::Text(TextEdit::SelectAll));
        context.event(Event::Text(TextEdit::Preedit {
            text: "temp".into(),
            selection: None,
        }));
        assert!(window_focus(&mut context, &mut restore, false));
        assert!(!context.accepts_text());
        assert!(window_focus(&mut context, &mut restore, true));
        assert_eq!(context.focused(), Some(id));
        assert!(!context.composing_text());
        assert_eq!(context.selected_text(), Some("Hello"));
        window_focus(&mut context, &mut restore, false);
        context.run(Size::new(400.0, 200.0), &mut MonospaceMeasurer, |_| {});
        assert!(!window_focus(&mut context, &mut restore, true));
    }
}

#[cfg(all(test, feature = "images"))]
mod clipboard_tests {
    use super::*;

    /// The round trip through the platform's own clipboard, which is all that
    /// is left to it: `straight_rgba` and the rule for private bytes have unit
    /// tests of their own. It takes over the system clipboard, so it is
    /// opt-in: `cargo test -p glassmere-winit --features images -- --ignored`.
    /// Under `xvfb-run` it takes over only the clipboard of that X server.
    #[test]
    #[ignore = "writes to the system clipboard"]
    fn an_image_and_private_bytes_survive_a_round_trip_through_the_platform() {
        let mut clipboard = HostClipboard::default();
        // Half-transparent blue, premultiplied as scenes hold it.
        let image = Image::from_premultiplied(2, 1, vec![255, 0, 0, 255, 0, 0, 64, 128])
            .expect("two pixels");
        clipboard.write_clip(Clip::text("Shape").with_image(image.clone()));
        let read = clipboard.read_clip();
        let (width, height, pixels) = read.image.as_ref().and_then(Image::pixels).expect("pixels");
        assert_eq!((width, height), (2, 1));
        assert_eq!(&pixels[..4], &[255, 0, 0, 255]);
        // Straight blue 128 out of alpha 128 comes back premultiplied to 64.
        assert_eq!(pixels[7], 128);
        assert!(pixels[6].abs_diff(64) <= 1, "{:?}", &pixels[4..]);

        // Private bytes come back while the text beside them is still ours.
        clipboard.write_clip(Clip::custom("app/shape", vec![7, 8]).with_text("Shape"));
        assert_eq!(
            clipboard.read_clip().bytes("app/shape"),
            Some(&[7, 8][..]),
            "the clipboard is still ours"
        );
        clipboard.write_clip(Clip::text("something else"));
        assert_eq!(clipboard.read_clip().bytes("app/shape"), None);
    }
}
