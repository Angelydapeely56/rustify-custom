//! Keyboard, pointer and text input.
//!
//! The window host turns platform events into [`Event`]s. The state of the
//! current frame is in [`Context::input`](crate::Context::input).

use crate::accessibility::Action;
use crate::context::Id;
use crate::geometry::{Vec2, vec2};

/// A key that widgets react to. Letters arrive lowercase in [`Key::Char`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Key {
    Enter,
    Escape,
    Tab,
    Space,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    F11,
    /// A character key, lowercase.
    Char(char),
}

/// Modifier keys held during a key press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Shift.
    pub shift: bool,
    /// Control.
    pub ctrl: bool,
    /// Alt, or Option on macOS.
    pub alt: bool,
    /// The key for shortcuts: Command on macOS, Control elsewhere.
    pub command: bool,
}

/// Something that happened since the last frame. Positions are in points.
#[derive(Clone, Debug)]
pub enum Event {
    /// The pointer moved to this position.
    PointerMoved(Vec2),
    /// The pointer left the window.
    PointerLeft,
    /// The primary button or a touch went down.
    PointerDown,
    /// The primary button or a touch went up.
    PointerUp,
    /// A touch finger pressed down (`id`, logical position).
    TouchStart(u64, Vec2),
    /// A touch finger moved (`id`, logical position).
    TouchMove(u64, Vec2),
    /// A touch finger lifted (`id`, logical position).
    TouchEnd(u64, Vec2),
    /// A touch sequence was cancelled by the system (`id`).
    TouchCancel(u64),
    /// The secondary button went down.
    SecondaryDown,
    /// The middle mouse button went down.
    MiddleDown,
    /// The middle mouse button went up.
    MiddleUp,
    /// The mouse back (X1) button was pressed.
    Back,
    /// The mouse forward (X2) button was pressed.
    Forward,
    /// The wheel or touchpad scrolled by this many points.
    Scroll(Vec2),
    /// A key was pressed.
    Key(Key),
    /// Text was typed.
    Text(String),
    /// The modifier keys changed.
    Modifiers(Modifiers),
    /// The window gained (`true`) or lost focus.
    Focus(bool),
    /// Text was pasted from the clipboard.
    Paste(String),
    /// Text an input method is composing and has not committed yet. The
    /// range is the cursor or selection inside it, in bytes. An empty string
    /// ends the composition.
    Preedit(String, Option<(usize, usize)>),
    /// A request from assistive technology, such as a screen reader.
    Access(Id, Action),
}

/// Text an input method is composing, shown at the caret of the focused
/// field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preedit {
    /// The text so far.
    pub text: String,
    /// The cursor or selection inside the text, in bytes.
    pub cursor: Option<(usize, usize)>,
}

/// Input state of the current frame.
#[derive(Clone, Debug, Default)]
pub struct Input {
    /// Pointer position, or `None` outside the window.
    pub pointer: Option<Vec2>,
    /// How far the pointer moved since the last frame.
    pub delta: Vec2,
    /// The primary button is down.
    pub down: bool,
    /// The primary button went down this frame.
    pub pressed: bool,
    /// The primary button went up this frame.
    pub released: bool,
    /// The secondary button went down this frame.
    pub secondary_clicked: bool,
    /// The middle mouse button went down this frame.
    pub middle_clicked: bool,
    /// The middle mouse button is down.
    pub middle_down: bool,
    /// The middle mouse button went up this frame.
    pub middle_released: bool,
    /// Where the last middle mouse button press started.
    pub middle_origin: Vec2,
    /// The mouse back button was pressed this frame.
    pub back: bool,
    /// The mouse forward button was pressed this frame.
    pub forward: bool,
    /// This frame's press is the second of a double click.
    pub double_clicked: bool,
    /// Where the last press started.
    pub press_origin: Vec2,
    /// Wheel movement this frame. Shift turns vertical movement sideways.
    pub scroll: Vec2,
    /// Vertical scroll received with the command modifier, even if released in this frame.
    pub command_scroll: f32,
    /// Keys pressed this frame. Widgets remove the ones they handle with
    /// [`Input::take_key`].
    pub keys: Vec<(Key, Modifiers)>,
    /// Text typed or pasted this frame.
    pub text: String,
    /// Modifier keys held now.
    pub modifiers: Modifiers,
    /// The window has keyboard focus.
    pub focused: bool,
    /// Text an input method is composing. Persists across frames.
    pub preedit: Option<Preedit>,
    last_press: f64,
    /// A press and its release in the same frame: the release waits one frame.
    deferred_up: bool,
    /// A middle press and its release in the same frame: the release waits one frame.
    deferred_middle_up: bool,
    /// Clears the pointer on the frame after a touch release so the release frame still clicks.
    deferred_left: bool,
    /// Active primary touch finger id.
    touch_id: Option<u64>,
    touch_started_at: f64,
    /// A primary touch finger is currently down.
    pub(crate) touch_active: bool,
    /// Position where the active touch began.
    pub(crate) touch_origin: Vec2,
    /// Movement of the primary touch finger during this frame.
    pub(crate) touch_delta: Vec2,
    /// The primary touch finger lifted on this frame.
    pub(crate) touch_ended: bool,
    /// The primary touch sequence was cancelled on this frame.
    pub(crate) touch_cancelled: bool,
}

impl Input {
    /// Creates the state of a focused window without input.
    pub fn new() -> Self {
        Self { focused: true, last_press: -10.0, ..Default::default() }
    }

    /// Starts a frame: clears what lasted one frame and applies `events`.
    pub(crate) fn begin(&mut self, events: &[Event], time: f64) {
        self.delta = Vec2::ZERO;
        self.pressed = false;
        self.released = false;
        self.secondary_clicked = false;
        self.middle_clicked = false;
        self.middle_released = false;
        self.back = false;
        self.forward = false;
        self.double_clicked = false;
        self.scroll = Vec2::ZERO;
        self.command_scroll = 0.;
        self.keys.clear();
        self.text.clear();
        self.touch_delta = Vec2::ZERO;
        self.touch_ended = false;
        self.touch_cancelled = false;
        if std::mem::take(&mut self.deferred_up) {
            self.released = true;
            self.down = false;
        } else if std::mem::take(&mut self.deferred_left) && !self.down && !self.middle_down {
            self.pointer = None;
        }
        if std::mem::take(&mut self.deferred_middle_up) {
            self.middle_released = true;
            self.middle_down = false;
        }
        for e in events {
            match e {
                Event::PointerMoved(p) => {
                    self.deferred_left = false;
                    if let Some(old) = self.pointer {
                        self.delta += *p - old;
                    }
                    self.pointer = Some(*p);
                }
                Event::PointerLeft => {
                    if !self.down && !self.middle_down {
                        self.pointer = None;
                    }
                }
                Event::PointerDown => {
                    self.deferred_left = false;
                    self.pressed = true;
                    self.down = true;
                    let p = self.pointer.unwrap_or(vec2(-1.0, -1.0));
                    self.double_clicked =
                        time - self.last_press < 0.35 && (p - self.press_origin).length() < 5.0;
                    self.last_press = if self.double_clicked { -10.0 } else { time };
                    self.press_origin = p;
                }
                Event::PointerUp => {
                    if self.pressed {
                        self.deferred_up = true;
                    } else {
                        self.released = true;
                        self.down = false;
                    }
                }
                Event::TouchStart(id, p) => {
                    if self.touch_id.is_some() {
                        continue;
                    }
                    self.touch_id = Some(*id);
                    self.touch_active = true;
                    self.touch_origin = *p;
                    self.touch_started_at = time;
                    self.deferred_left = false;
                    self.pointer = Some(*p);
                    self.pressed = true;
                    self.down = true;
                    self.double_clicked =
                        time - self.last_press < 0.35 && (*p - self.press_origin).length() < 18.0;
                    self.last_press = if self.double_clicked { -10.0 } else { time };
                    self.press_origin = *p;
                }
                Event::TouchMove(id, p) => {
                    if self.touch_id != Some(*id) {
                        continue;
                    }
                    let old = self.pointer.unwrap_or(*p);
                    let d = *p - old;
                    self.delta += d;
                    self.touch_delta += d;
                    self.pointer = Some(*p);
                }
                Event::TouchEnd(id, p) => {
                    if self.touch_id != Some(*id) {
                        continue;
                    }
                    let old = self.pointer.unwrap_or(*p);
                    let d = *p - old;
                    self.delta += d;
                    self.touch_delta += d;
                    self.pointer = Some(*p);
                    self.touch_id = None;
                    self.touch_active = false;
                    self.touch_ended = true;
                    if self.pressed {
                        self.deferred_up = true;
                    } else {
                        self.released = true;
                        self.down = false;
                    }
                    // Keep `pointer` on the release frame so clicks register, then clear next frame.
                    self.deferred_left = true;
                }
                Event::TouchCancel(id) => {
                    if self.touch_id != Some(*id) {
                        continue;
                    }
                    self.touch_id = None;
                    self.touch_active = false;
                    self.touch_cancelled = true;
                    self.down = false;
                    self.pressed = false;
                    self.released = false;
                    self.deferred_up = false;
                    self.deferred_left = false;
                    self.pointer = None;
                }
                Event::SecondaryDown => self.secondary_clicked = true,
                Event::MiddleDown => {
                    self.middle_clicked = true;
                    self.middle_down = true;
                    self.middle_origin = self.pointer.unwrap_or(vec2(-1.0, -1.0));
                }
                Event::MiddleUp => {
                    if self.middle_clicked {
                        self.deferred_middle_up = true;
                    } else {
                        self.middle_released = true;
                        self.middle_down = false;
                    }
                }
                Event::Back => self.back = true,
                Event::Forward => self.forward = true,
                Event::Scroll(d) => {
                    self.scroll += *d;
                    if self.modifiers.command && !self.modifiers.shift && !self.modifiers.alt {
                        self.command_scroll += d.y;
                    }
                }
                Event::Key(k) => self.keys.push((*k, self.modifiers)),
                Event::Text(t) => self.text.push_str(t),
                Event::Paste(t) => self.text.push_str(t),
                Event::Preedit(t, c) => {
                    self.preedit = (!t.is_empty()).then(|| Preedit { text: t.clone(), cursor: *c });
                }
                Event::Access(..) => {}
                Event::Modifiers(m) => self.modifiers = *m,
                Event::Focus(f) => {
                    self.focused = *f;
                    if !*f {
                        self.touch_id = None;
                        self.touch_active = false;
                        self.deferred_left = false;
                    }
                    if !*f && self.down {
                        self.down = false;
                        self.released = true;
                    }
                    if !*f && self.middle_down {
                        self.middle_down = false;
                        self.middle_released = true;
                    }
                }
            }
        }
        // Shift turns a mouse wheel sideways.
        if self.modifiers.shift && self.scroll.x == 0.0 {
            self.scroll = vec2(self.scroll.y, 0.0);
        }
    }

    /// Another frame is needed to deliver everything.
    pub(crate) fn pending(&self) -> bool {
        self.deferred_up || self.deferred_middle_up || self.deferred_left
    }

    /// How long the active primary touch has been held down, in seconds.
    pub(crate) fn touch_held_for(&self, time: f64) -> Option<f64> {
        self.touch_active.then(|| (time - self.touch_started_at).max(0.0))
    }

    /// Returns `true` if `key` was pressed this frame and no widget took it.
    pub fn key(&self, key: Key) -> bool {
        self.keys.iter().any(|x| x.0 == key)
    }

    /// Returns `true` if `key` was pressed this frame, and removes it so
    /// widgets drawn later do not see it.
    pub fn take_key(&mut self, key: Key) -> bool {
        let n = self.keys.len();
        self.keys.retain(|x| x.0 != key);
        n != self.keys.len()
    }

    /// Returns `true` if the mouse back button was pressed this frame.
    pub fn take_back(&mut self) -> bool {
        std::mem::take(&mut self.back)
    }

    /// Returns `true` if the mouse forward button was pressed this frame.
    pub fn take_forward(&mut self) -> bool {
        std::mem::take(&mut self.forward)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn middle_click_is_a_one_frame_event_without_a_primary_press() {
        let mut i = Input::new();
        i.begin(&[Event::PointerMoved(vec2(10.0, 20.0)), Event::MiddleDown], 1.);
        assert!(i.middle_clicked && i.middle_down && !i.middle_released);
        assert_eq!(i.middle_origin, vec2(10.0, 20.0));
        assert!(!i.pressed && !i.down && !i.secondary_clicked);
        i.begin(&[], 2.);
        assert!(!i.middle_clicked && i.middle_down && !i.middle_released);
        i.begin(&[Event::MiddleUp], 3.);
        assert!(!i.middle_down && i.middle_released);
        i.begin(&[], 4.);
        assert!(!i.middle_down && !i.middle_released);
    }

    #[test]
    fn middle_click_within_one_frame_is_not_lost() {
        let mut i = Input::new();
        i.begin(&[Event::PointerMoved(vec2(5.0, 6.0)), Event::MiddleDown, Event::MiddleUp], 0.0);
        assert!(i.middle_clicked && i.middle_down && !i.middle_released && i.pending());
        i.begin(&[], 0.016);
        assert!(!i.middle_clicked && !i.middle_down && i.middle_released);
    }

    #[test]
    fn click_within_one_frame_is_not_lost() {
        let mut i = Input::new();
        i.begin(&[Event::PointerMoved(vec2(1.0, 1.0)), Event::PointerDown, Event::PointerUp], 0.0);
        assert!(i.pressed && i.down && !i.released && i.pending());
        i.begin(&[], 0.016);
        assert!(!i.pressed && !i.down && i.released);
    }

    #[test]
    fn double_click() {
        let mut i = Input::new();
        for (t, want) in [(0.0, false), (0.2, true), (0.3, false)] {
            i.begin(&[Event::PointerMoved(vec2(1.0, 1.0)), Event::PointerDown], t);
            assert_eq!(i.double_clicked, want);
            i.begin(&[Event::PointerUp], t + 0.05);
        }
    }

    #[test]
    fn touch_tap_keeps_pointer_on_release_frame_then_clears() {
        let mut i = Input::new();
        i.begin(&[Event::TouchStart(1, vec2(40.0, 50.0))], 0.0);
        assert!(i.pressed && i.down && i.touch_active);
        assert_eq!(i.pointer, Some(vec2(40.0, 50.0)));

        i.begin(&[Event::TouchEnd(1, vec2(40.0, 50.0))], 0.05);
        assert!(i.released && !i.down && !i.touch_active && i.touch_ended);
        assert_eq!(i.pointer, Some(vec2(40.0, 50.0)), "pointer must remain on release frame so clicks register");
        assert!(i.pending());

        i.begin(&[], 0.066);
        assert!(!i.released && i.pointer.is_none(), "pointer clears on the following frame");
    }

    #[test]
    fn quick_same_frame_touch_tap_delivers_release_then_clears_pointer() {
        let mut i = Input::new();
        i.begin(&[Event::TouchStart(7, vec2(10.0, 20.0)), Event::TouchEnd(7, vec2(10.0, 20.0))], 0.0);
        assert!(i.pressed && i.down && !i.released && i.pending());
        assert_eq!(i.pointer, Some(vec2(10.0, 20.0)));

        i.begin(&[], 0.016);
        assert!(i.released && !i.down && i.pending());
        assert_eq!(i.pointer, Some(vec2(10.0, 20.0)));

        i.begin(&[], 0.032);
        assert!(!i.released && i.pointer.is_none());
    }

    #[test]
    fn touch_cancel_aborts_without_release_and_ignores_second_finger() {
        let mut i = Input::new();
        i.begin(&[Event::TouchStart(1, vec2(10.0, 10.0)), Event::TouchStart(2, vec2(99.0, 99.0))], 0.0);
        assert_eq!(i.pointer, Some(vec2(10.0, 10.0)));
        i.begin(&[Event::TouchMove(2, vec2(120.0, 120.0))], 0.016);
        assert_eq!(i.pointer, Some(vec2(10.0, 10.0)));
        i.begin(&[Event::TouchCancel(1)], 0.032);
        assert!(i.touch_cancelled && !i.down && !i.released && i.pointer.is_none());
    }
}
