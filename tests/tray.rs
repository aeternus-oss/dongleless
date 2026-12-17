use std::time::Duration;

use dongleless::connect::State;
use dongleless::texts::Texts;
use dongleless::tray::{
    Action, Choice, Event, ICO_HEADER_BYTES, Menu, Request, Shell, Tray, UpdateItem, color,
    icon_event, legacy_icon_event, state_icon,
};

const AMBER: [u8; 3] = [0xe0, 0xa1, 0x00];
const GREEN: [u8; 3] = [0x2e, 0x9e, 0x44];

fn number(icon: &[u8], offset: usize, bytes: usize) -> u32 {
    icon[offset..offset + bytes]
        .iter()
        .rev()
        .fold(0, |total, &byte| total << 8 | u32::from(byte))
}

/// The BGRA pixel counted from the top left; the bitmap is stored bottom up.
fn pixel(icon: &[u8], x: usize, y: usize, size: usize) -> [u8; 4] {
    let offset = ICO_HEADER_BYTES + 40 + ((size - 1 - y) * size + x) * 4;
    icon[offset..offset + 4].try_into().unwrap()
}

/// A point of the badge that no glyph reaches, as red, green and blue.
fn background(icon: &[u8], size: usize) -> [u8; 3] {
    let [blue, green, red, _] = pixel(icon, size * 22 / 32, size * 13 / 32, size);
    [red, green, blue]
}

/// Which pixels of the badge are white: the shape of its glyph.
fn glyph(state: State, size: u32) -> Vec<bool> {
    let icon = state_icon(state, size);
    let size = size as usize;
    (0..size * size)
        .map(|at| {
            let from_center = |index: usize| (index as f64 + 0.5) / size as f64 - 0.69;
            from_center(at % size).hypot(from_center(at / size)) <= 0.31
                && pixel(&icon, at % size, at / size, size) == [0xff; 4]
        })
        .collect()
}

const STATES: [State; 4] = [
    State::Ready,
    State::Waiting,
    State::NotInstalled,
    State::Error,
];

#[test]
fn an_icon_is_a_32_bit_ico_with_a_transparent_corner() {
    let icon = state_icon(State::Ready, 32);

    assert_eq!([0, 2, 4].map(|at| number(&icon, at, 2)), [0, 1, 1]);
    assert_eq!(icon[6..8], [32, 32]);
    assert_eq!([10, 12].map(|at| number(&icon, at, 2)), [1, 32]);
    // Header, BGRA pixels and the 1-bit mask; the header declares both heights.
    assert_eq!(number(&icon, 14, 4), 40 + 32 * 32 * 4 + 32 * 4);
    assert_eq!(number(&icon, 18, 4), 22);
    assert_eq!(icon.len(), 22 + 40 + 32 * 32 * 4 + 32 * 4);
    assert_eq!([22, 26, 30].map(|at| number(&icon, at, 4)), [40, 32, 64]);
    assert_eq!(background(&icon, 32), GREEN);
    assert_eq!(pixel(&icon, 0, 0, 32), [0; 4]);
}

#[test]
fn the_icon_carries_the_approved_mark_beside_the_badge() {
    for state in STATES {
        let icon = state_icon(state, 32);

        // The white dot at the centre of the waves, and the pink square above it.
        assert_eq!(pixel(&icon, 14, 14, 32), [0xff; 4]);
        let [blue, green, red, alpha] = pixel(&icon, 16, 3, 32);
        assert!(red > 200 && green < 100 && blue > 100 && alpha == 255);
    }
}

#[test]
fn an_icon_without_version_4_opens_the_menu_on_either_button() {
    assert_eq!(legacy_icon_event(0x202), Some(Event::MenuRequested));
    assert_eq!(legacy_icon_event(0x205), Some(Event::MenuRequested));
    assert_eq!(legacy_icon_event(0x200), None);
}

#[test]
fn each_state_has_its_colour() {
    assert_eq!(color(State::Ready), GREEN);
    assert_eq!(color(State::Waiting), AMBER);
    assert_eq!(color(State::NotInstalled), [0x8a, 0x8a, 0x8a]);
    assert_eq!(color(State::Error), [0xc6, 0x28, 0x28]);
}

#[test]
fn each_state_differs_by_its_glyph_at_every_small_icon_size() {
    for size in [16, 20, 24, 32, 48] {
        let glyphs = STATES.map(|state| glyph(state, size));
        for (at, shown) in glyphs.iter().enumerate() {
            assert!(shown.contains(&true), "no glyph at {size}");
            assert!(!glyphs[at + 1..].contains(shown), "same glyph at {size}");
        }
    }
}

#[test]
fn left_click_right_click_and_keyboard_open_the_menu() {
    // NIN_SELECT, NIN_KEYSELECT and WM_CONTEXTMENU, as notify-icon version 4 sends them.
    for notification in [0x400, 0x401, 0x7b] {
        assert_eq!(icon_event(notification), Some(Event::MenuRequested));
    }
    // Button messages arrive too; acting on them would open the menu twice.
    for notification in [0x200, 0x201, 0x202, 0x204, 0x205] {
        assert_eq!(icon_event(notification), None);
    }
}

#[derive(Debug, PartialEq)]
enum Call {
    Notify(Action, String, [u8; 3]),
    Retry(Option<u64>),
    Remove,
    Menu(String, Option<(String, bool)>, String),
}

#[derive(Default)]
struct FakeShell {
    calls: Vec<Call>,
    picks: Option<Choice>,
    refuses: bool,
    refused: Vec<Action>,
    sizes: Vec<u32>,
    size: Option<u32>,
    retries: bool,
}

impl Shell for FakeShell {
    fn icon_size(&mut self) -> u32 {
        self.size.unwrap_or(32)
    }

    fn show(&mut self, action: Action, image: &[u8], tooltip: &str) -> bool {
        // The image is an icon file without its header: the width is at offset 4.
        let size = image[4];
        self.sizes.push(u32::from(size));
        let size = usize::from(size);
        let at = 40 + ((size - 1 - size * 13 / 32) * size + size * 22 / 32) * 4;
        let shown = [image[at + 2], image[at + 1], image[at]];
        self.calls
            .push(Call::Notify(action, tooltip.to_owned(), shown));
        !self.refuses && !self.refused.contains(&action)
    }

    fn retry_after(&mut self, delay: Option<Duration>) {
        if self.retries {
            self.calls
                .push(Call::Retry(delay.map(|delay| delay.as_secs())));
        }
    }

    fn notify(&mut self, _title: &str, _body: &str) -> bool {
        true
    }

    fn remove(&mut self) {
        self.calls.push(Call::Remove);
    }

    fn pick(&mut self, menu: &Menu<'_>) -> Option<Choice> {
        let update = menu.update.map(|item| match item {
            UpdateItem::Offered(text) => (text.to_owned(), true),
            UpdateItem::Running(text) => (text.to_owned(), false),
        });
        self.calls.push(Call::Menu(
            menu.status.to_owned(),
            update,
            menu.quit.to_owned(),
        ));
        self.picks
    }
}

fn notified(action: Action, language: &str, state: State) -> Call {
    let tooltip = Texts::load(language).state_text(state).to_owned();
    Call::Notify(action, tooltip, color(state))
}

#[test]
fn the_icon_shows_each_state_and_is_removed_at_the_end() {
    let tray = Tray::new(Texts::load("en"));
    let mut shell = FakeShell::default();

    assert_eq!(tray.handle(Event::IconMissing, &mut shell), None);
    tray.set_state(State::Ready);
    assert_eq!(tray.handle(Event::Refresh, &mut shell), None);
    assert_eq!(tray.handle(Event::Destroyed, &mut shell), None);

    assert_eq!(
        shell.calls,
        [
            notified(Action::Add, "en", State::Waiting),
            notified(Action::Modify, "en", State::Ready),
            Call::Remove,
        ]
    );
}

#[test]
fn a_spanish_windows_gets_the_spanish_tooltip() {
    let tray = Tray::new(Texts::load("es-MX"));
    let mut shell = FakeShell::default();

    tray.handle(Event::IconMissing, &mut shell);

    let tooltip = "Esperando a Lovense Connect. Ábrelo y espera unos segundos.";
    assert_eq!(
        shell.calls,
        [Call::Notify(Action::Add, tooltip.to_owned(), AMBER)]
    );
}

#[test]
fn the_menu_has_the_state_line_and_quit_and_picking_it_quits() {
    let tray = Tray::new(Texts::load("es"));
    let mut shell = FakeShell {
        picks: Some(Choice::Quit),
        ..FakeShell::default()
    };
    tray.set_state(State::Ready);

    assert_eq!(
        tray.handle(Event::MenuRequested, &mut shell),
        Some(Request::Quit)
    );

    let status = Texts::load("es").state_text(State::Ready).to_owned();
    assert_eq!(shell.calls, [Call::Menu(status, None, "Salir".to_owned())]);
}

#[test]
fn closing_the_menu_without_a_choice_keeps_running() {
    let tray = Tray::new(Texts::load("en"));

    assert_eq!(
        tray.handle(Event::MenuRequested, &mut FakeShell::default()),
        None
    );
}

#[test]
fn a_request_to_close_the_window_quits_without_removing_the_icon() {
    let tray = Tray::new(Texts::load("en"));
    let mut shell = FakeShell::default();

    assert_eq!(
        tray.handle(Event::CloseRequested, &mut shell),
        Some(Request::Quit)
    );
    assert_eq!(shell.calls, []);
}

#[test]
fn the_icon_returns_with_the_current_state_when_explorer_restarts() {
    let tray = Tray::new(Texts::load("en"));
    let mut shell = FakeShell {
        refuses: true,
        ..FakeShell::default()
    };
    tray.handle(Event::IconMissing, &mut shell);
    tray.set_state(State::Ready);
    shell.refuses = false;

    tray.handle(Event::IconMissing, &mut shell);

    assert_eq!(
        shell.calls.last(),
        Some(&notified(Action::Add, "en", State::Ready))
    );
}

fn menu_with_update(texts: &Texts, update: Option<(&str, bool)>) -> Call {
    Call::Menu(
        texts.state_text(State::Waiting).to_owned(),
        update.map(|(text, enabled)| (text.to_owned(), enabled)),
        texts.quit().to_owned(),
    )
}

#[test]
fn the_menu_offers_no_update_until_one_is_found() {
    let texts = Texts::load("en");
    let tray = Tray::new(texts.clone());
    let mut shell = FakeShell::default();

    tray.handle(Event::MenuRequested, &mut shell);
    tray.offer_update();
    tray.handle(Event::MenuRequested, &mut shell);

    assert_eq!(
        shell.calls,
        [
            menu_with_update(&texts, None),
            menu_with_update(&texts, Some((texts.update_available(), true))),
        ]
    );
}

#[test]
fn picking_the_update_asks_for_it_once_and_shows_it_running() {
    let texts = Texts::load("es");
    let tray = Tray::new(texts.clone());
    let mut shell = FakeShell {
        picks: Some(Choice::Update),
        ..FakeShell::default()
    };
    tray.offer_update();

    assert_eq!(
        tray.handle(Event::MenuRequested, &mut shell),
        Some(Request::Update)
    );
    assert_eq!(tray.handle(Event::MenuRequested, &mut shell), None);
    assert_eq!(
        shell.calls.last(),
        Some(&menu_with_update(
            &texts,
            Some((texts.update_restart(), false))
        ))
    );
}

#[test]
fn a_failed_update_is_offered_again() {
    let texts = Texts::load("en");
    let tray = Tray::new(texts.clone());
    let mut shell = FakeShell {
        picks: Some(Choice::Update),
        ..FakeShell::default()
    };
    tray.offer_update();
    tray.handle(Event::MenuRequested, &mut shell);

    tray.update_failed();

    assert_eq!(
        tray.handle(Event::MenuRequested, &mut shell),
        Some(Request::Update)
    );
}

#[test]
fn finding_the_update_again_while_it_runs_keeps_it_running() {
    let texts = Texts::load("en");
    let tray = Tray::new(texts.clone());
    let mut shell = FakeShell {
        picks: Some(Choice::Update),
        ..FakeShell::default()
    };
    tray.offer_update();
    tray.handle(Event::MenuRequested, &mut shell);

    tray.offer_update();

    assert_eq!(tray.handle(Event::MenuRequested, &mut shell), None);
}

fn retrying() -> FakeShell {
    FakeShell {
        retries: true,
        refuses: true,
        ..FakeShell::default()
    }
}

#[test]
fn a_failed_add_is_retried_with_backoff_until_the_icon_shows_the_current_state() {
    let tray = Tray::new(Texts::load("en"));
    let mut shell = retrying();

    tray.handle(Event::IconMissing, &mut shell);
    for _ in 0..7 {
        tray.handle(Event::Retry, &mut shell);
    }
    let delays: Vec<_> = shell
        .calls
        .iter()
        .filter_map(|call| match call {
            Call::Retry(delay) => *delay,
            _ => None,
        })
        .collect();
    assert_eq!(delays, [1, 2, 4, 8, 16, 32, 60, 60]);

    tray.set_state(State::Ready);
    shell.refuses = false;
    shell.calls.clear();
    tray.handle(Event::Retry, &mut shell);
    tray.handle(Event::Retry, &mut shell);

    assert_eq!(
        shell.calls,
        [notified(Action::Add, "en", State::Ready), Call::Retry(None)]
    );
}

#[test]
fn a_change_of_state_adds_an_icon_that_is_still_missing() {
    let tray = Tray::new(Texts::load("en"));
    let mut shell = FakeShell {
        refuses: true,
        ..FakeShell::default()
    };
    tray.handle(Event::IconMissing, &mut shell);
    shell.refuses = false;
    shell.calls.clear();
    tray.set_state(State::Ready);

    tray.handle(Event::Refresh, &mut shell);

    assert_eq!(shell.calls, [notified(Action::Add, "en", State::Ready)]);
}

#[test]
fn a_failed_modify_adds_the_icon_again() {
    let tray = Tray::new(Texts::load("en"));
    let mut shell = FakeShell::default();
    tray.handle(Event::IconMissing, &mut shell);
    shell.refused = vec![Action::Modify];
    shell.calls.clear();
    tray.set_state(State::Error);

    tray.handle(Event::Refresh, &mut shell);

    assert_eq!(
        shell.calls,
        [
            notified(Action::Modify, "en", State::Error),
            notified(Action::Add, "en", State::Error),
        ]
    );
}

#[test]
fn the_icon_is_drawn_at_the_small_icon_size_of_the_moment() {
    let tray = Tray::new(Texts::load("en"));
    let mut shell = FakeShell {
        size: Some(16),
        ..FakeShell::default()
    };
    tray.handle(Event::IconMissing, &mut shell);
    shell.size = Some(24);
    tray.handle(Event::Refresh, &mut shell);

    assert_eq!(shell.sizes, [16, 24]);
}

#[test]
fn a_second_launch_asks_nothing_of_the_tray() {
    let tray = Tray::new(Texts::load("en"));
    let mut shell = FakeShell::default();

    assert_eq!(tray.handle(Event::SecondLaunch, &mut shell), None);
    assert_eq!(shell.calls, []);
}

#[cfg(windows)]
#[test]
fn the_real_windows_api_runs_the_tray_to_the_end() {
    use dongleless::win32::shell::Window;

    let tray = Tray::new(Texts::load("en"));
    let handler = |event: Event, shell: &mut dyn Shell| {
        tray.handle(event, shell);
    };
    let window = Window::create(&handler).unwrap();
    let poster = window.poster();
    tray.set_state(State::Ready);
    poster.refresh();
    poster.stop();

    window.run().unwrap();
}
