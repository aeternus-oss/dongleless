use std::time::Duration;

use dongleless::connect::State;
use dongleless::texts::{Texts, locale_tags};
use dongleless::tray::{
    Action, Choice, Event, ICO_HEADER_BYTES, Menu, Request, Shell, Tray, UpdateItem, color,
    opens_menu, state_icon,
};

const AMBER: [u8; 3] = [0xe0, 0xa1, 0x00];
const GREEN: [u8; 3] = [0x2e, 0x9e, 0x44];
const WHITE: [u8; 3] = [0xff, 0xff, 0xff];
const STATES: [State; 4] = [
    State::Ready,
    State::Waiting,
    State::NotInstalled,
    State::Error,
];

fn number(icon: &[u8], offset: usize, bytes: usize) -> u32 {
    icon[offset..offset + bytes]
        .iter()
        .rev()
        .fold(0, |total, &byte| total << 8 | u32::from(byte))
}

/// The red, green, blue and alpha at a point counted from the top left, in the 256-unit
/// square of the mark; the bitmap is stored bottom up.
fn pixel(icon: &[u8], x: usize, y: usize) -> ([u8; 3], u8) {
    let size = usize::from(icon[6]);
    let (x, y) = (x * size / 256, y * size / 256);
    let at = ICO_HEADER_BYTES + 40 + ((size - 1 - y) * size + x) * 4;
    ([icon[at + 2], icon[at + 1], icon[at]], icon[at + 3])
}

/// A point of the badge beside its glyph.
fn badge_colour(icon: &[u8]) -> [u8; 3] {
    pixel(icon, 190, 242).0
}

#[test]
fn an_icon_is_a_32_bit_ico_of_the_size_asked_with_transparent_corners() {
    for size in [16u32, 20, 32, 48] {
        let icon = state_icon(State::Ready, size);

        let (side, mask) = (size as usize, (size.div_ceil(32) * 4 * size) as usize);
        assert_eq!([0, 2, 4].map(|at| number(&icon, at, 2)), [0, 1, 1]);
        assert_eq!(icon[6..8], [size as u8, size as u8]);
        assert_eq!([10, 12].map(|at| number(&icon, at, 2)), [1, 32]);
        assert_eq!(number(&icon, 18, 4), 22);
        assert_eq!(icon.len(), 22 + 40 + side * side * 4 + mask);
        assert_eq!(
            [22, 26, 30].map(|at| number(&icon, at, 4)),
            [40, size, size * 2]
        );
        assert_eq!(pixel(&icon, 0, 0).1, 0);
    }
}

#[test]
fn the_icon_is_the_pink_mark_with_a_white_dot_and_a_state_badge() {
    for state in STATES {
        let icon = state_icon(state, 64);

        assert_eq!(pixel(&icon, 128, 128), (WHITE, 255));
        let ([red, green, blue], alpha) = pixel(&icon, 128, 32);
        assert!(red > 200 && green < 100 && blue > 90 && alpha == 255);
        assert_eq!(badge_colour(&icon), color(state));
    }
}

#[test]
fn each_state_has_a_badge_glyph_of_its_own_even_without_colour() {
    for size in [16u32, 32] {
        let glyphs = STATES.map(|state| {
            let icon = state_icon(state, size);
            let side = size as usize;
            // The white pixels of the badge's quarter of the icon.
            (side / 2..side)
                .flat_map(|y| (side / 2..side).map(move |x| (x, y)))
                .map(|(x, y)| {
                    let at = ICO_HEADER_BYTES + 40 + ((side - 1 - y) * side + x) * 4;
                    icon[at..at + 3].iter().all(|&channel| channel > 0xc0)
                })
                .collect::<Vec<bool>>()
        });
        for (index, glyph) in glyphs.iter().enumerate() {
            assert!(!glyphs[index + 1..].contains(glyph), "{size} px: {index}");
        }
    }
}

#[test]
fn each_state_has_its_colour() {
    assert_eq!(color(State::Ready), GREEN);
    assert_eq!(color(State::Waiting), AMBER);
    assert_eq!(color(State::NotInstalled), [0x8a, 0x8a, 0x8a]);
    assert_eq!(color(State::Error), [0xc6, 0x28, 0x28]);
}

#[derive(Debug, PartialEq)]
enum Call {
    Notify(Action, String, [u8; 3]),
    Remove,
    Retry(u64),
    Balloon(String, String),
    Menu(String, Option<(String, bool)>, String),
}

#[derive(Default)]
struct FakeShell {
    calls: Vec<Call>,
    picks: Option<Choice>,
    refuses: bool,
    refuses_modify: bool,
    size: Option<u32>,
    shown_size: u8,
    submenu: Option<Submenu>,
}

/// The title of the Language submenu and its entries as tag, label and check mark.
type Submenu = (String, Vec<(Option<&'static str>, String, bool)>);

impl Shell for FakeShell {
    fn icon_size(&self) -> u32 {
        self.size.unwrap_or(32)
    }

    fn show_icon(&mut self, action: Action, image: &[u8], tooltip: &str) -> bool {
        // The middle of the bottom of the badge tells which state is shown.
        let side = self.icon_size() as usize;
        self.shown_size = image[4];
        let (x, y) = (190 * side / 256, 242 * side / 256);
        let at = 40 + ((side - 1 - y) * side + x) * 4;
        let shown = [image[at + 2], image[at + 1], image[at]];
        self.calls
            .push(Call::Notify(action, tooltip.to_owned(), shown));
        !(self.refuses || self.refuses_modify && action == Action::Modify)
    }

    fn retry_after(&mut self, delay: Duration) {
        self.calls.push(Call::Retry(delay.as_secs()));
    }

    fn notify(&mut self, title: &str, body: &str) -> bool {
        self.calls
            .push(Call::Balloon(title.to_owned(), body.to_owned()));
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
        let entries = menu
            .languages
            .iter()
            .map(|item| (item.tag, item.label.to_owned(), item.checked))
            .collect();
        self.submenu = Some((menu.language_title.to_owned(), entries));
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
fn the_language_submenu_lists_same_as_windows_checked_and_each_locale_by_its_own_name() {
    let tray = Tray::new(Texts::load("es"));
    let mut shell = FakeShell::default();

    tray.handle(Event::MenuRequested, &mut shell);

    let entries = [
        (None, "Igual que Windows"),
        (Some("en"), "English"),
        (Some("es"), "Español"),
        (Some("pt-BR"), "Português (Brasil)"),
        (Some("ru"), "Русский"),
        (Some("fr"), "Français"),
        (Some("de"), "Deutsch"),
        (Some("ja"), "日本語"),
        (Some("it"), "Italiano"),
        (Some("pl"), "Polski"),
        (Some("ko"), "한국어"),
        (Some("zh-Hans"), "简体中文"),
        (Some("ro"), "Română"),
    ]
    .map(|(tag, label)| (tag, label.to_owned(), tag.is_none()));
    assert_eq!(shell.submenu, Some(("Idioma".to_owned(), entries.to_vec())));
}

#[test]
fn picking_a_language_asks_for_it() {
    for tag in [Some("de"), None] {
        let tray = Tray::new(Texts::load("en"));
        let mut shell = FakeShell {
            picks: Some(Choice::Language(tag)),
            ..FakeShell::default()
        };

        assert_eq!(
            tray.handle(Event::MenuRequested, &mut shell),
            Some(Request::Language(tag))
        );
    }
}

#[test]
fn new_texts_switch_the_tooltip_the_menu_and_the_check_mark() {
    let tray = Tray::new(Texts::load("en"));
    let mut shell = FakeShell::default();
    tray.handle(Event::IconMissing, &mut shell);
    shell.calls.clear();

    tray.use_texts(Texts::load("de"), Some("de"));
    tray.handle(Event::Refresh, &mut shell);
    tray.handle(Event::MenuRequested, &mut shell);

    assert_eq!(tray.texts(), Texts::load("de"));
    assert_eq!(
        shell.calls,
        [
            notified(Action::Modify, "de", State::Waiting),
            menu_with_update(&Texts::load("de"), None),
        ]
    );
    let (title, entries) = shell.submenu.unwrap();
    assert_eq!(title, "Sprache");
    let checked: Vec<_> = entries.iter().filter(|(.., checked)| *checked).collect();
    assert_eq!(checked, [&(Some("de"), "Deutsch".to_owned(), true)]);
}

#[test]
fn a_language_pick_is_saved_and_switches_the_tooltip() {
    for (choice, language) in [(Some("de"), "de"), (None, "en")] {
        let tray = Tray::new(Texts::load("es"));
        let mut shell = FakeShell::default();
        tray.handle(Event::IconMissing, &mut shell);
        shell.calls.clear();
        let mut saved = Vec::new();

        let applied = tray.apply_language(
            choice,
            Texts::load(language),
            |tag| {
                saved.push(tag.map(str::to_owned));
                Ok(())
            },
            &mut shell,
        );

        assert!(applied.is_ok());
        assert_eq!(saved, [choice.map(str::to_owned)]);
        assert_eq!(
            shell.calls,
            [notified(Action::Modify, language, State::Waiting)]
        );

        tray.handle(Event::MenuRequested, &mut shell);
        let (_, entries) = shell.submenu.take().unwrap();
        let checked: Vec<_> = entries.iter().filter(|(.., checked)| *checked).collect();
        assert_eq!(checked.len(), 1);
        assert_eq!(checked[0].0, choice);
    }
}

#[test]
fn a_language_pick_that_cannot_be_saved_still_applies() {
    let tray = Tray::new(Texts::load("en"));
    let mut shell = FakeShell::default();
    tray.handle(Event::IconMissing, &mut shell);

    let applied = tray.apply_language(
        Some("de"),
        Texts::load("de"),
        |_| Err(std::io::Error::other("denied")),
        &mut shell,
    );

    assert!(applied.is_err());
    assert_eq!(tray.texts(), Texts::load("de"));
}

#[test]
fn every_shipped_locale_is_in_the_language_submenu() {
    let tray = Tray::new(Texts::load("en"));
    let mut shell = FakeShell::default();

    tray.handle(Event::MenuRequested, &mut shell);

    let (_, entries) = shell.submenu.unwrap();
    let mut listed: Vec<&str> = entries.iter().filter_map(|(tag, ..)| *tag).collect();
    listed.sort_unstable();
    let mut shipped: Vec<&str> = locale_tags().collect();
    shipped.sort_unstable();
    assert_eq!(listed, shipped);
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

#[test]
fn a_refused_add_is_retried_with_a_growing_delay_until_the_icon_appears() {
    let tray = Tray::new(Texts::load("en"));
    let mut shell = FakeShell {
        refuses: true,
        ..FakeShell::default()
    };

    tray.handle(Event::IconMissing, &mut shell);
    for _ in 0..7 {
        tray.handle(Event::RetryDue, &mut shell);
    }
    let delays: Vec<u64> = shell
        .calls
        .iter()
        .filter_map(|call| match call {
            Call::Retry(seconds) => Some(*seconds),
            _ => None,
        })
        .collect();
    assert_eq!(delays, [1, 2, 4, 8, 16, 32, 60, 60]);

    tray.set_state(State::Ready);
    shell.refuses = false;
    shell.calls.clear();
    tray.handle(Event::RetryDue, &mut shell);
    tray.handle(Event::RetryDue, &mut shell);

    assert_eq!(shell.calls, [notified(Action::Add, "en", State::Ready)]);
}

#[test]
fn a_refused_change_adds_the_icon_again() {
    let tray = Tray::new(Texts::load("en"));
    let mut shell = FakeShell::default();
    tray.handle(Event::IconMissing, &mut shell);
    shell.refuses_modify = true;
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
fn the_icon_is_drawn_at_the_size_the_shell_asks_for() {
    let tray = Tray::new(Texts::load("en"));
    let mut shell = FakeShell {
        size: Some(20),
        ..FakeShell::default()
    };

    tray.handle(Event::IconMissing, &mut shell);

    assert_eq!(shell.shown_size, 20);
}

#[test]
fn a_left_or_right_click_opens_the_menu_in_either_notification_version() {
    const LEFT_UP: u32 = 0x0202;
    const RIGHT_UP: u32 = 0x0205;
    const CONTEXT_MENU: u32 = 0x007b;
    const SELECT: u32 = 0x0400;
    const KEY_SELECT: u32 = 0x0401;
    const MOUSE_MOVE: u32 = 0x0200;
    let opens = |version_4| {
        [
            LEFT_UP,
            RIGHT_UP,
            CONTEXT_MENU,
            SELECT,
            KEY_SELECT,
            MOUSE_MOVE,
        ]
        .map(|message| opens_menu(version_4, message))
    };

    // Version 4 sends the button messages too, which would open the menu twice.
    assert_eq!(opens(true), [false, false, true, true, true, false]);
    assert_eq!(opens(false), [true, true, false, false, false, false]);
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
