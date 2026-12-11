use ardia_state::model::Orientation;
use ardia_state::settings::SettingsPatch;
use ardia_state::shortcuts::Platform;
use ardia_state::tabs::FindState;
use ardia_state::{Action, TabId};
use gpui::{Bounds, Pixels, TestAppContext, WindowButton, WindowButtonLayout};

use super::support::Browser;
use crate::content::find_bar::{FIND_RIGHT, FIND_TOP};
use crate::window::caption_buttons::{arrange_as, draw_as};

struct Drawn;

impl Drawn {
    fn on(platform: Platform, buttons: Option<WindowButtonLayout>) -> Drawn {
        draw_as(Some(platform));
        arrange_as(buttons);
        Drawn
    }
}

impl Drop for Drawn {
    fn drop(&mut self) {
        draw_as(None);
        arrange_as(None);
        crate::sidebar::motion_clock::run_freely();
    }
}

const NO_BUTTONS: [Option<WindowButton>; 3] = [None, None, None];

fn desktops() -> [(&'static str, Platform, Option<WindowButtonLayout>); 4] {
    use WindowButton::{Close, Maximize, Minimize};
    [
        ("Windows", Platform::Windows, None),
        (
            "Linux, buttons on the right",
            Platform::Linux,
            Some(WindowButtonLayout {
                left: NO_BUTTONS,
                right: [Some(Minimize), Some(Maximize), Some(Close)],
            }),
        ),
        (
            "Linux, buttons on the left",
            Platform::Linux,
            Some(WindowButtonLayout {
                left: [Some(Close), Some(Minimize), Some(Maximize)],
                right: NO_BUTTONS,
            }),
        ),
        (
            "Linux, close alone",
            Platform::Linux,
            Some(WindowButtonLayout {
                left: NO_BUTTONS,
                right: [Some(Close), None, None],
            }),
        ),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Panes {
    One,
    SideBySide,
    Stacked,
}

impl Panes {
    fn cleared(self) -> Vec<bool> {
        match self {
            Panes::One => vec![true],
            Panes::SideBySide => vec![false, true],
            Panes::Stacked => vec![true, false],
        }
    }
}

fn set(browser: &Browser, cx: &mut TestAppContext, key: &str, value: &str) {
    browser.act(
        cx,
        Action::UpdateSettings {
            patch: SettingsPatch::new().set(key, value),
            from_sync: false,
        },
    );
    browser.redraw(cx);
}

fn leaked(prefix: &str, tab: &TabId) -> &'static str {
    Box::leak(format!("{prefix}:{tab}").into_boxed_str())
}

fn points(bounds: Bounds<Pixels>) -> [f32; 4] {
    [
        f32::from(bounds.left()),
        f32::from(bounds.top()),
        f32::from(bounds.right()),
        f32::from(bounds.bottom()),
    ]
}

struct Scene {
    browser: Browser,
    tabs: Vec<TabId>,
}

impl Scene {
    fn open(
        cx: &mut TestAppContext,
        panes: Panes,
        address_bar: &str,
        sidebar_hidden: bool,
    ) -> Scene {
        let browser = Browser::open(cx);
        cx.update(|cx| cx.set_reduce_motion(true));
        set(&browser, cx, "windowButtons", "native");
        set(&browser, cx, "addressBar", address_bar);
        let first = browser.active();
        let tabs = if panes == Panes::One {
            vec![first]
        } else {
            let second = browser.new_tab(cx, "https://second.example/");
            browser.act(
                cx,
                Action::SplitTabs {
                    tabs: vec![first.clone(), second.clone()],
                    orientation: if panes == Panes::SideBySide {
                        Orientation::Horizontal
                    } else {
                        Orientation::Vertical
                    },
                },
            );
            browser.act(cx, Action::ActivateTab { tab: first.clone() });
            vec![first, second]
        };
        if sidebar_hidden {
            browser
                .handle
                .update(cx, |view, window, cx| {
                    view.handle(crate::msg::Msg::command("toggleSidebar"), window, cx);
                    view.dock.snap(0.0);
                })
                .expect("the window is open");
        }
        for tab in &tabs {
            browser.act(
                cx,
                Action::SetFind {
                    tab: tab.clone(),
                    find: FindState {
                        open: true,
                        query: "corner".into(),
                        ..Default::default()
                    },
                },
            );
        }
        browser.redraw(cx);
        Scene { browser, tabs }
    }

    fn plate(&self, cx: &mut TestAppContext) -> Option<Bounds<Pixels>> {
        self.browser.bounds(cx, "caption-corner-plate")
    }

    fn page(&self, cx: &mut TestAppContext) -> Bounds<Pixels> {
        let page = self
            .browser
            .view(cx, |view| view.layout.map(|layout| layout.page()))
            .expect("the window is laid out");
        Bounds::new(
            gpui::point(gpui::px(page.x), gpui::px(page.y)),
            gpui::size(gpui::px(page.w), gpui::px(page.h)),
        )
    }

    fn bars(&self, cx: &mut TestAppContext) -> Vec<(Bounds<Pixels>, Bounds<Pixels>)> {
        let active = self.browser.active();
        let page = self.page(cx);
        self.tabs
            .iter()
            .map(|tab| {
                let selector = if *tab == active {
                    "find-bar"
                } else {
                    "find-bar-pane"
                };
                let bar = self
                    .browser
                    .bounds(cx, selector)
                    .unwrap_or_else(|| panic!("{tab}: {selector} is drawn"));
                let pane = if self.tabs.len() == 1 {
                    page
                } else {
                    self.browser
                        .bounds(cx, leaked("pane", tab))
                        .unwrap_or_else(|| panic!("{tab}: its pane is drawn"))
                };
                (bar, pane)
            })
            .collect()
    }
}

fn cleared_of(
    case: &str,
    bar: Bounds<Pixels>,
    pane: Bounds<Pixels>,
    plate: Option<Bounds<Pixels>>,
) -> bool {
    let [bar_left, bar_top, bar_right, bar_bottom] = points(bar);
    let [_, pane_top, pane_right, _] = points(pane);
    assert!(
        (pane_right - FIND_RIGHT - bar_right).abs() < 0.5,
        "{case}: the bar keeps to its pane's right edge: {bar:?} in {pane:?}"
    );
    let beside = plate.filter(|plate| {
        let [left, _, right, bottom] = points(*plate);
        bar_left < right && bar_right > left && pane_top < bottom
    });
    let Some(plate) = beside else {
        assert!(
            (bar_top - pane_top - FIND_TOP).abs() < 0.5,
            "{case}: a bar clear of the plate stays {FIND_TOP} pt under its pane's top: {bar:?} in {pane:?}"
        );
        return false;
    };
    let [left, top, right, bottom] = points(plate);
    let wide = bar_right.min(right) - bar_left.max(left);
    let tall = bar_bottom.min(bottom) - bar_top.max(top);
    assert!(
        wide <= 0.0 || tall <= 0.0,
        "{case}: the find bar {bar:?} overlaps the window buttons' corner plate {plate:?} by {wide:.1} x {tall:.1} pt"
    );
    assert!(
        (bar_top - bottom - FIND_TOP).abs() < 0.5,
        "{case}: the bar sits {FIND_TOP} pt under the plate at {bottom}: {bar:?}"
    );
    true
}

#[gpui::test]
fn with_the_sidebar_hidden_the_find_bar_clears_the_window_buttons_corner_plate(
    cx: &mut TestAppContext,
) {
    for (desktop, platform, buttons) in desktops() {
        let _drawn = Drawn::on(platform, buttons);
        for panes in [Panes::One, Panes::SideBySide, Panes::Stacked] {
            let scene = Scene::open(cx, panes, "sidebar", true);
            let case = format!("{desktop}, {panes:?}");
            let plate = scene.plate(cx);
            assert!(plate.is_some(), "{case}: the window buttons sit on a plate");
            let cleared: Vec<bool> = scene
                .bars(cx)
                .into_iter()
                .enumerate()
                .map(|(index, (bar, pane))| {
                    cleared_of(&format!("{case}, pane {index}"), bar, pane, plate)
                })
                .collect();
            assert_eq!(
                cleared,
                panes.cleared(),
                "{case}: only the pane under the window buttons moves its bar"
            );
        }
    }
}

#[gpui::test]
fn the_find_bar_keeps_the_page_corner_where_no_corner_plate_is_drawn(cx: &mut TestAppContext) {
    for (case, platform, address_bar, sidebar_hidden) in [
        ("macOS, sidebar hidden", Platform::Mac, "sidebar", true),
        (
            "Windows, address bar in the toolbar",
            Platform::Windows,
            "toolbar",
            true,
        ),
        (
            "Windows, sidebar docked",
            Platform::Windows,
            "sidebar",
            false,
        ),
        ("Linux, sidebar docked", Platform::Linux, "sidebar", false),
    ] {
        let _drawn = Drawn::on(platform, None);
        let scene = Scene::open(cx, Panes::One, address_bar, sidebar_hidden);
        assert_eq!(scene.plate(cx), None, "{case}: no corner plate");
        for (index, (bar, pane)) in scene.bars(cx).into_iter().enumerate() {
            assert!(
                !cleared_of(&format!("{case}, pane {index}"), bar, pane, None),
                "{case}: nothing to clear"
            );
        }
    }
}
