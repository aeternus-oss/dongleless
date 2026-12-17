use dongleless::connect::State;
use dongleless::texts::Texts;
use dongleless::tray::{circle_icon, color, Action, Event, Shell, Tray, ICO_HEADER_BYTES};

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

#[test]
fn a_circle_icon_is_a_32_bit_ico_with_a_transparent_corner() {
    let icon = circle_icon(GREEN, 32);

    assert_eq!([0, 2, 4].map(|at| number(&icon, at, 2)), [0, 1, 1]);
    assert_eq!(icon[6..8], [32, 32]);
    assert_eq!([10, 12].map(|at| number(&icon, at, 2)), [1, 32]);
    // Header, BGRA pixels and the 1-bit mask; the header declares both heights.
    assert_eq!(number(&icon, 14, 4), 40 + 32 * 32 * 4 + 32 * 4);
    assert_eq!(number(&icon, 18, 4), 22);
    assert_eq!(icon.len(), 22 + 40 + 32 * 32 * 4 + 32 * 4);
    assert_eq!([22, 26, 30].map(|at| number(&icon, at, 4)), [40, 32, 64]);
    assert_eq!(pixel(&icon, 16, 16, 32), [0x44, 0x9e, 0x2e, 0xff]);
    assert_eq!(pixel(&icon, 0, 0, 32), [0; 4]);
}

#[test]
fn a_circle_icon_takes_another_size() {
    let icon = circle_icon([0xc6, 0x28, 0x28], 16);

    assert_eq!(icon[6..8], [16, 16]);
    assert_eq!(pixel(&icon, 8, 8, 16), [0x28, 0x28, 0xc6, 0xff]);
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
    Menu(String, String),
}

#[derive(Default)]
struct FakeShell {
    calls: Vec<Call>,
    picks_quit: bool,
    refuses: bool,
}

impl Shell for FakeShell {
    fn notify(&mut self, action: Action, image: &[u8], tooltip: &str) -> bool {
        // The colour of the middle pixel tells which circle is shown.
        let middle = 40 + (16 * 32 + 16) * 4;
        let shown = [image[middle + 2], image[middle + 1], image[middle]];
        self.calls
            .push(Call::Notify(action, tooltip.to_owned(), shown));
        !self.refuses
    }

    fn remove(&mut self) {
        self.calls.push(Call::Remove);
    }

    fn pick_quit(&mut self, status: &str, quit: &str) -> bool {
        self.calls
            .push(Call::Menu(status.to_owned(), quit.to_owned()));
        self.picks_quit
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

    assert!(!tray.handle(Event::IconMissing, &mut shell));
    tray.set_state(State::Ready);
    assert!(!tray.handle(Event::Refresh, &mut shell));
    assert!(!tray.handle(Event::Destroyed, &mut shell));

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
        picks_quit: true,
        ..FakeShell::default()
    };
    tray.set_state(State::Ready);

    assert!(tray.handle(Event::MenuRequested, &mut shell));

    let status = Texts::load("es").state_text(State::Ready).to_owned();
    assert_eq!(shell.calls, [Call::Menu(status, "Salir".to_owned())]);
}

#[test]
fn closing_the_menu_without_a_choice_keeps_running() {
    let tray = Tray::new(Texts::load("en"));

    assert!(!tray.handle(Event::MenuRequested, &mut FakeShell::default()));
}

#[test]
fn a_request_to_close_the_window_quits_without_removing_the_icon() {
    let tray = Tray::new(Texts::load("en"));
    let mut shell = FakeShell::default();

    assert!(tray.handle(Event::CloseRequested, &mut shell));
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
