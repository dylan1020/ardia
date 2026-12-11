#[cfg(target_os = "macos")]
mod mac {
    use std::path::PathBuf;
    use std::sync::Arc;

    use ardia_state::model::TabLayout;
    use ardia_state::settings::SettingsPatch;
    use ardia_state::windows::WindowKind;
    use ardia_state::{Action, NewTab, TabId, WindowId};
    use gpui::{
        AnyWindowHandle, HeadlessAppContext, Modifiers, MouseButton, MouseDownEvent,
        MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point,
    };

    use ardia_ui::mock::MockUiHost;
    use ardia_ui::pages::bookmarks::edits;
    use ardia_ui::{OpenWindowTarget, UiHost, bind_global_keybindings, open_browser_window};

    struct Shot {
        cx: HeadlessAppContext,
        host: Arc<MockUiHost>,
        window: WindowId,
        handle: AnyWindowHandle,
    }

    impl Shot {
        fn open(prepare: impl FnOnce(&MockUiHost, &WindowId)) -> Shot {
            let platform = gpui_platform::current_platform(true);
            let mut cx = HeadlessAppContext::with_platform(
                platform.text_system(),
                Arc::new(()),
                gpui_platform::current_headless_renderer,
            );
            cx.update(bind_global_keybindings);
            let host = MockUiHost::fresh();
            let window = host
                .open_window(WindowKind::Main, Some("https://example.com/docs/start"))
                .expect("a window");
            prepare(&host, &window);
            let shared: Arc<dyn UiHost> = host.clone();
            let handle = cx
                .update(|cx| {
                    open_browser_window(
                        shared,
                        OpenWindowTarget {
                            window_id: window.clone(),
                            ..OpenWindowTarget::default()
                        },
                        cx,
                    )
                })
                .expect("the window opens");
            let mut shot = Shot {
                cx,
                host,
                window,
                handle,
            };
            shot.settle();
            shot
        }

        fn settle(&mut self) {
            for _ in 0..30 {
                self.cx.run_until_parked();
                std::thread::sleep(std::time::Duration::from_millis(16));
                self.cx
                    .update_window(self.handle, |_, window, _| window.refresh())
                    .expect("the window is open");
            }
            self.cx.run_until_parked();
        }

        fn act(&mut self, action: Action) {
            self.host.dispatch(action);
            self.settle();
        }

        fn pointer(&mut self, at: Point<Pixels>) {
            self.cx
                .update_window(self.handle, |_, window, cx| {
                    window.dispatch_event(
                        PlatformInput::MouseMove(MouseMoveEvent {
                            position: at,
                            pressed_button: None,
                            modifiers: Modifiers::none(),
                        }),
                        cx,
                    );
                })
                .expect("the window is open");
            self.settle();
        }

        fn save(&mut self, name: &str, top: u32, height: u32) {
            let image = self
                .cx
                .capture_screenshot(self.handle)
                .expect("an offscreen render");
            let scale = image.width() as f32
                / self
                    .cx
                    .update_window(self.handle, |_, window, _| {
                        f32::from(window.viewport_size().width)
                    })
                    .expect("the window is open");
            let y = (top as f32 * scale) as u32;
            let h = ((height as f32 * scale) as u32).min(image.height() - y);
            let crop = image::imageops::crop_imm(&image, 0, y, image.width(), h).to_image();
            let dir = PathBuf::from(
                std::env::var("ARDIA_SHOTS").unwrap_or_else(|_| "/tmp/ardia-shots".into()),
            );
            std::fs::create_dir_all(&dir).expect("the shots folder");
            let label = std::env::var("ARDIA_SHOT_LABEL").unwrap_or_else(|_| "now".into());
            let path = dir.join(format!("{name}-{label}.png"));
            crop.save(&path).expect("the png is written");
            eprintln!("wrote {}", path.display());
        }

        fn film_frame(&mut self, name: &str, n: usize, width: u32, height: u32) {
            self.cx
                .update_window(self.handle, |_, window, _| window.refresh())
                .expect("the window is open");
            self.cx.run_until_parked();
            let image = self
                .cx
                .capture_screenshot(self.handle)
                .expect("an offscreen render");
            let scale = image.width() as f32
                / self
                    .cx
                    .update_window(self.handle, |_, window, _| {
                        f32::from(window.viewport_size().width)
                    })
                    .expect("the window is open");
            let w = ((width as f32 * scale) as u32).min(image.width());
            let h = ((height as f32 * scale) as u32).min(image.height());
            let crop = image::imageops::crop_imm(&image, 0, 0, w, h).to_image();
            let dir = PathBuf::from(
                std::env::var("ARDIA_SHOTS").unwrap_or_else(|_| "/tmp/ardia-shots".into()),
            );
            std::fs::create_dir_all(&dir).expect("the shots folder");
            let label = std::env::var("ARDIA_SHOT_LABEL").unwrap_or_else(|_| "now".into());
            let path = dir.join(format!("{name}-{label}-{n:02}.png"));
            crop.save(&path).expect("the png is written");
        }
    }

    fn shoot_the_handoff_card() {
        for dark in [false, true] {
            let look = if dark { "dark" } else { "light" };
            let mut shot = Shot::open(|host, _| {
                host.dispatch(Action::UpdateSettings {
                    patch: SettingsPatch::new().set("appearance", look),
                    from_sync: false,
                });
            });
            let tab = shot
                .host
                .store()
                .snapshot()
                .active_tab(shot.window.as_str())
                .map(|tab| tab.id.clone())
                .expect("an active tab");
            shot.save(&format!("handoff-before-{look}"), 0, 2000);
            shot.host.set_page_overlay(
                tab.clone(),
                ardia_ui::window::page_overlays::PageOverlay {
                    handoff: Some(ardia_ui::window::page_overlays::HandoffCard {
                        id: "shot".into(),
                        site: "example.com".into(),
                        reason: "Solve the CAPTCHA to continue".into(),
                        hint: Some("when your account opens".into()),
                        collapsed: false,
                    }),
                    ..Default::default()
                },
            );
            shot.settle();
            shot.save(&format!("handoff-card-{look}"), 0, 2000);
            shot.host
                .set_page_overlay(tab, ardia_ui::window::page_overlays::PageOverlay::default());
            shot.settle();
            shot.save(&format!("handoff-after-{look}"), 0, 2000);
        }
    }

    fn shoot_the_handoff_pill() {
        for dark in [false, true] {
            let look = if dark { "dark" } else { "light" };
            let mut shot = Shot::open(|host, _| {
                host.dispatch(Action::UpdateSettings {
                    patch: SettingsPatch::new().set("appearance", look),
                    from_sync: false,
                });
            });
            let tab = shot
                .host
                .store()
                .snapshot()
                .active_tab(shot.window.as_str())
                .map(|tab| tab.id.clone())
                .expect("an active tab");
            shot.host.set_page_overlay(
                tab,
                ardia_ui::window::page_overlays::PageOverlay {
                    handoff: Some(ardia_ui::window::page_overlays::HandoffCard {
                        id: "shot".into(),
                        site: "example.com".into(),
                        reason: "Solve the CAPTCHA to continue".into(),
                        hint: Some("when your account opens".into()),
                        collapsed: true,
                    }),
                    ..Default::default()
                },
            );
            shot.settle();
            shot.save(&format!("handoff-pill-{look}"), 0, 2000);
        }
    }

    fn shoot_the_agent_mark() {
        for dark in [false, true] {
            let look = if dark { "dark" } else { "light" };
            let mut shot = Shot::open(|host, _| {
                host.dispatch(Action::UpdateSettings {
                    patch: SettingsPatch::new().set("appearance", look),
                    from_sync: false,
                });
            });
            let tab = shot
                .host
                .store()
                .snapshot()
                .active_tab(shot.window.as_str())
                .map(|tab| tab.id.clone())
                .expect("an active tab");
            shot.host.set_agent_holds(tab.clone(), true);
            shot.host.set_page_overlay(
                tab,
                ardia_ui::window::page_overlays::PageOverlay {
                    agent: true,
                    cursor: Some((220, 140)),
                    ..Default::default()
                },
            );
            shot.settle();
            shot.save(&format!("agent-mark-{look}"), 0, 2000);
        }
    }

    fn shoot_a_hovered_strip_tab() {
        let mut tabs: Vec<TabId> = Vec::new();
        let mut shot = Shot::open(|host, window| {
            host.dispatch(Action::SetTabLayout {
                window: Some(window.clone()),
                layout: TabLayout::Top,
            });
            for n in 0..12 {
                let outcome = host
                    .store()
                    .dispatch(Action::NewTab {
                        window: window.clone(),
                        tab: NewTab {
                            url: Some(format!("https://w59.example/{n}")),
                            ..NewTab::default()
                        },
                    })
                    .expect("a new tab");
                if let Some(tab) = outcome.tab {
                    host.dispatch(Action::UpdatePage {
                        tab: tab.clone(),
                        update: ardia_state::actions::PageUpdate {
                            title: Some("New Tab Title Long Enough".into()),
                            ..Default::default()
                        },
                    });
                    tabs.push(tab);
                }
            }
        });
        let hovered = tabs[3].clone();
        let anchor = ardia_ui::sidebar::strip_hover::with(shot.window.as_str(), |s| {
            s.anchors.get(&hovered).copied()
        })
        .expect("the chip is placed");
        shot.pointer(anchor.center());
        shot.save("strip-hovered-tab", 0, 60);
    }

    fn gradient_theme(host: &MockUiHost, appearance: &str) {
        let theme: Arc<ardia_theme::ProfileTheme> = Arc::new(
            serde_json::from_value(serde_json::json!({
                "angle": 90, "grain": 0.4, "intensity": 1, "mode": appearance,
                "texture": "grain", "translucency": 0,
                "stops": [
                    {"color": {"a": 1, "r": 0.18, "g": 0.62, "b": 0.36}, "x": 0.1, "y": 0.5},
                    {"color": {"a": 1, "r": 0.22, "g": 0.38, "b": 0.86}, "x": 0.9, "y": 0.5}
                ]
            }))
            .expect("a profile theme"),
        );
        let profiles: Vec<ardia_state::ProfileId> = host.store().snapshot().profile_order.to_vec();
        for profile in profiles {
            host.dispatch(Action::UpdateProfile {
                profile,
                patch: ardia_state::ProfilePatch {
                    theme: Some(Some(Arc::clone(&theme))),
                    ..Default::default()
                },
            });
        }
    }

    fn hover_and_rest(shot: &mut Shot, at: Point<Pixels>) {
        shot.pointer(at);
        shot.pointer(gpui::point(at.x + gpui::px(2.), at.y));
        for _ in 0..20 {
            shot.cx.advance_clock(std::time::Duration::from_millis(100));
            shot.settle();
        }
    }

    fn shoot_the_tab_hover_cards() {
        let variants: [(&str, &str, &str, bool, bool); 8] = [
            ("dark-glass", "dark", "glass", false, false),
            ("dark-classic", "dark", "classic", false, false),
            ("light-glass", "light", "glass", false, false),
            ("light-classic", "light", "classic", false, false),
            ("gradient-dark-glass", "dark", "glass", false, true),
            ("gradient-light-classic", "light", "classic", false, true),
            ("minimalism-dark", "dark", "glass", true, false),
            ("minimalism-light", "light", "classic", true, false),
        ];
        for (name, appearance, style, minimalism, gradient) in variants {
            for strip in [false, true] {
                let mut tabs: Vec<TabId> = Vec::new();
                let mut shot = Shot::open(|host, window| {
                    tabs = titled_tabs(host, window, 6);
                    host.dispatch(Action::UpdateSettings {
                        patch: SettingsPatch::new()
                            .set("appearance", appearance)
                            .set("spacesFollowAppearance", false)
                            .set("interfaceStyle", style)
                            .set("minimalismMode", minimalism),
                        from_sync: false,
                    });
                    if gradient {
                        gradient_theme(host, appearance);
                    }
                    if strip {
                        host.dispatch(Action::SetTabLayout {
                            window: Some(window.clone()),
                            layout: TabLayout::Top,
                        });
                    }
                });
                let hovered = tabs[2].clone();
                let at = if strip {
                    ardia_ui::sidebar::strip_hover::with(shot.window.as_str(), |s| {
                        s.anchors.get(&hovered).copied()
                    })
                    .expect("the chip is placed")
                    .center()
                } else {
                    row_centre(&mut shot, hovered.as_str())
                };
                hover_and_rest(&mut shot, at);
                let place = if strip { "strip" } else { "sidebar" };
                shot.save(&format!("hover-card-{place}-{name}"), 0, 360);
            }
        }
    }

    fn shoot_the_bookmarks_bar_on_a_light_site_in_a_dark_window() {
        let mut shot = Shot::open(|host, _| {
            host.dispatch(Action::UpdateSettings {
                patch: SettingsPatch::new()
                    .set("bookmarksBar", "always")
                    .set("appearance", "dark"),
                from_sync: false,
            });
        });
        let profile = shot
            .host
            .store()
            .snapshot()
            .window(shot.window.as_str())
            .map(|w| ardia_ui::bookmarks_bar::bookmark_profile(&w.profile_id))
            .expect("the window's profile");
        edits::add_url_to_bar(
            shot.host.store(),
            &profile,
            "W59 Index",
            "http://127.0.0.1:8753/",
        )
        .expect("a bookmark");
        edits::add_url_to_bar(
            shot.host.store(),
            &profile,
            "W59 Lettered",
            "https://w59.example/",
        )
        .expect("a bookmark");
        let tab = shot
            .host
            .store()
            .snapshot()
            .active_tab(shot.window.as_str())
            .map(|t| t.id.clone())
            .expect("an active tab");
        shot.act(Action::UpdatePage {
            tab,
            update: ardia_state::actions::PageUpdate {
                theme_color: Some(Some(ardia_theme::RgbaColor::WHITE)),
                ..Default::default()
            },
        });
        shot.save("bookmarks-bar-light-site-dark-window", 0, 110);
    }

    fn titled_tabs(host: &MockUiHost, window: &WindowId, count: usize) -> Vec<TabId> {
        host.dispatch(Action::UpdateSettings {
            patch: SettingsPatch::new()
                .set("newTabPosition", "nextToCurrent")
                .set("appearance", "dark"),
            from_sync: false,
        });
        (0..count)
            .filter_map(|n| {
                let tab = host
                    .store()
                    .dispatch(Action::NewTab {
                        window: window.clone(),
                        tab: NewTab {
                            url: Some(format!("https://w63.example/{n}")),
                            ..NewTab::default()
                        },
                    })
                    .expect("a new tab")
                    .tab?;
                host.dispatch(Action::UpdatePage {
                    tab: tab.clone(),
                    update: ardia_state::actions::PageUpdate {
                        title: Some(format!("Tab {}", n + 1)),
                        ..Default::default()
                    },
                });
                Some(tab)
            })
            .collect()
    }

    struct Film {
        name: &'static str,
        lead: Option<Action>,
        act: Action,
        frames: usize,
        width: u32,
        height: u32,
    }

    fn roll(shot: &mut Shot, film: Film) {
        let frame = std::time::Duration::from_micros(16_667);
        ardia_ui::sidebar::motion_clock::step_by_hand();
        for _ in 0..15 {
            ardia_ui::sidebar::motion_clock::advance(frame);
            shot.film_frame(film.name, 0, film.width, film.height);
        }
        if let Some(lead) = film.lead {
            shot.host.dispatch(lead);
            for _ in 0..3 {
                ardia_ui::sidebar::motion_clock::advance(frame);
                shot.film_frame(film.name, 0, film.width, film.height);
            }
        }
        shot.host.dispatch(film.act);
        for n in 1..=film.frames {
            shot.film_frame(film.name, n, film.width, film.height);
            ardia_ui::sidebar::motion_clock::advance(frame);
        }
        ardia_ui::sidebar::motion_clock::run_freely();
    }

    fn film_a_new_tab_opening_next_to_the_current_one() {
        let mut tabs: Vec<TabId> = Vec::new();
        let mut shot = Shot::open(|host, window| tabs = titled_tabs(host, window, 9));
        shot.act(Action::ActivateTab {
            tab: tabs[3].clone(),
        });
        let window = shot.window.clone();
        roll(
            &mut shot,
            Film {
                name: "new-tab-insert",
                lead: None,
                act: Action::NewTab {
                    window,
                    tab: NewTab::default(),
                },
                frames: 14,
                width: 200,
                height: 560,
            },
        );
    }

    fn film_a_new_tab_opening_above_the_new_tab_row() {
        for appearance in ["dark", "light"] {
            let mut tabs: Vec<TabId> = Vec::new();
            let mut shot = Shot::open(|host, window| tabs = titled_tabs(host, window, 6));
            shot.act(Action::UpdateSettings {
                patch: SettingsPatch::new()
                    .set("newTabPosition", "bottom")
                    .set("appearance", appearance),
                from_sync: false,
            });
            shot.act(Action::ActivateTab {
                tab: tabs[5].clone(),
            });
            let window = shot.window.clone();
            roll(
                &mut shot,
                Film {
                    name: if appearance == "dark" {
                        "new-tab-end-dark"
                    } else {
                        "new-tab-end-light"
                    },
                    lead: None,
                    act: Action::NewTab {
                        window,
                        tab: NewTab::default(),
                    },
                    frames: 12,
                    width: 220,
                    height: 400,
                },
            );
        }
    }

    fn film_a_group_folding_right_after_a_new_tab() {
        let mut tabs: Vec<TabId> = Vec::new();
        let mut shot = Shot::open(|host, window| tabs = titled_tabs(host, window, 6));
        shot.act(Action::CreateGroup {
            tabs: vec![tabs[1].clone(), tabs[2].clone()],
            name: "Reading".into(),
        });
        shot.act(Action::ActivateTab {
            tab: tabs[4].clone(),
        });
        let group = shot
            .host
            .store()
            .snapshot()
            .group_of(tabs[1].as_str())
            .map(|g| g.id.clone())
            .expect("the group");
        let window = shot.window.clone();
        roll(
            &mut shot,
            Film {
                name: "fold-after-new-tab",
                lead: Some(Action::NewTab {
                    window,
                    tab: NewTab::default(),
                }),
                act: Action::UpdateGroup {
                    group,
                    patch: ardia_state::actions::GroupPatch {
                        collapsed: Some(true),
                        ..Default::default()
                    },
                },
                frames: 14,
                width: 200,
                height: 460,
            },
        );
    }

    fn film_a_group_folding(name: &'static str, active: Option<usize>, unfold: bool) {
        let mut tabs: Vec<TabId> = Vec::new();
        let mut shot = Shot::open(|host, window| tabs = titled_tabs(host, window, 7));
        shot.act(Action::CreateGroup {
            tabs: vec![tabs[1].clone(), tabs[2].clone(), tabs[3].clone()],
            name: "Reading".into(),
        });
        shot.act(Action::ActivateTab {
            tab: tabs[active.map_or(5, |ix| ix + 1)].clone(),
        });
        let group = shot
            .host
            .store()
            .snapshot()
            .group_of(tabs[1].as_str())
            .map(|g| g.id.clone())
            .expect("the group");
        let fold = |collapsed| Action::UpdateGroup {
            group: group.clone(),
            patch: ardia_state::actions::GroupPatch {
                collapsed: Some(collapsed),
                ..Default::default()
            },
        };
        if unfold {
            shot.act(fold(true));
        }
        roll(
            &mut shot,
            Film {
                name,
                lead: None,
                act: fold(!unfold),
                frames: 12,
                width: 200,
                height: 400,
            },
        );
    }

    fn film_folding_a_group_holding_the_active_tab() {
        film_a_group_folding("fold-holding-active", Some(0), false);
    }

    fn film_unfolding_a_group_holding_the_active_tab() {
        film_a_group_folding("unfold-holding-active", Some(0), true);
    }

    fn film_folding_a_group_with_the_active_tab_outside() {
        film_a_group_folding("fold-active-outside", None, false);
    }

    fn film_a_space_switch_between_top_apps_and_none() {
        for appearance in ["dark", "light"] {
            let mut spaces = None;
            let mut shot = Shot::open(|host, window| {
                host.dispatch(Action::UpdateSettings {
                    patch: SettingsPatch::new()
                        .set("addressBar", "sidebar")
                        .set("appearance", appearance),
                    from_sync: false,
                });
                let open = |name: &str| -> TabId {
                    host.store()
                        .dispatch(Action::NewTab {
                            window: window.clone(),
                            tab: NewTab {
                                url: Some(format!("https://{name}.example/")),
                                ..NewTab::default()
                            },
                        })
                        .expect("a new tab")
                        .tab
                        .expect("the tab")
                };
                let (home, top_row) = {
                    let state = host.store().snapshot();
                    let opened = state.window(window.as_str()).expect("the window");
                    (
                        opened.profile_id.clone(),
                        opened
                            .active_tab()
                            .cloned()
                            .expect("the window's first tab"),
                    )
                };
                for name in ["tasks", "search"] {
                    host.dispatch(Action::SetPin {
                        tab: open(name),
                        pin: Some(ardia_state::model::TabPin::TILE),
                    });
                }
                open("home-second");
                host.dispatch(Action::ActivateTab { tab: top_row });
                host.dispatch(Action::CreateProfile {
                    name: "Work".into(),
                    color: None,
                    icon: None,
                });
                let work = host
                    .store()
                    .snapshot()
                    .profile_order
                    .iter()
                    .find(|p| **p != home)
                    .cloned()
                    .expect("the work space");
                host.dispatch(Action::SwitchProfile {
                    window: window.clone(),
                    profile: work.clone(),
                });
                let work_top = host
                    .store()
                    .snapshot()
                    .window(window.as_str())
                    .and_then(|opened| opened.active_tab().cloned());
                let first = open("work-first");
                open("work-second");
                host.dispatch(Action::ActivateTab {
                    tab: work_top.unwrap_or(first),
                });
                host.dispatch(Action::SwitchProfile {
                    window: window.clone(),
                    profile: home.clone(),
                });
                spaces = Some((home, work));
            });
            let (home, work) = spaces.expect("two spaces");
            let name = format!("space-switch-top-apps-{appearance}");
            let frame = std::time::Duration::from_micros(16_667);
            ardia_ui::sidebar::motion_clock::step_by_hand();
            for _ in 0..15 {
                ardia_ui::sidebar::motion_clock::advance(frame);
                shot.film_frame(&name, 0, 240, 240);
            }
            let mut n = 0;
            for profile in [work, home] {
                shot.host.dispatch(Action::SwitchProfile {
                    window: shot.window.clone(),
                    profile,
                });
                for _ in 0..30 {
                    n += 1;
                    shot.film_frame(&name, n, 240, 240);
                    ardia_ui::sidebar::motion_clock::advance(frame);
                }
            }
            ardia_ui::sidebar::motion_clock::run_freely();
        }
    }

    fn film_the_sidebar_closing() {
        let mut tabs: Vec<TabId> = Vec::new();
        let mut shot = Shot::open(|host, window| tabs = titled_tabs(host, window, 6));
        shot.act(Action::ActivateTab {
            tab: tabs[3].clone(),
        });
        let window = shot.window.clone();
        roll(
            &mut shot,
            Film {
                name: "sidebar-close",
                lead: None,
                act: Action::ToggleSidebar { window },
                frames: 14,
                width: 260,
                height: 460,
            },
        );
    }

    enum Step {
        Down(Point<Pixels>),
        Move(Point<Pixels>),
        Up(Point<Pixels>),
        Wait(usize),
    }

    fn mouse(shot: &mut Shot, input: PlatformInput) {
        shot.cx
            .update_window(shot.handle, |_, window, cx| {
                window.dispatch_event(input, cx);
            })
            .expect("the window is open");
        shot.cx.run_until_parked();
    }

    fn drive(shot: &mut Shot, name: &str, steps: Vec<Step>, width: u32, height: u32) {
        let frame = std::time::Duration::from_micros(16_667);
        let mut n = 0;
        let tick = |shot: &mut Shot, n: &mut usize| {
            std::thread::sleep(frame);
            ardia_ui::sidebar::motion_clock::advance(frame);
            *n += 1;
            shot.film_frame(name, *n, width, height);
        };
        ardia_ui::sidebar::motion_clock::step_by_hand();
        shot.film_frame(name, 0, width, height);
        for step in steps {
            match step {
                Step::Down(at) => mouse(
                    shot,
                    PlatformInput::MouseDown(MouseDownEvent {
                        button: MouseButton::Left,
                        position: at,
                        modifiers: Modifiers::none(),
                        click_count: 1,
                        first_mouse: false,
                    }),
                ),
                Step::Move(at) => mouse(
                    shot,
                    PlatformInput::MouseMove(MouseMoveEvent {
                        position: at,
                        pressed_button: Some(MouseButton::Left),
                        modifiers: Modifiers::none(),
                    }),
                ),
                Step::Up(at) => mouse(
                    shot,
                    PlatformInput::MouseUp(MouseUpEvent {
                        button: MouseButton::Left,
                        position: at,
                        modifiers: Modifiers::none(),
                        click_count: 1,
                    }),
                ),
                Step::Wait(frames) => {
                    for _ in 0..frames {
                        tick(shot, &mut n);
                    }
                    continue;
                }
            }
            tick(shot, &mut n);
        }
        ardia_ui::sidebar::motion_clock::run_freely();
    }

    fn placed(shot: &mut Shot, key: &str) -> (f32, f32, f32) {
        shot.settle();
        ardia_ui::sidebar::list_motion::row_frames(shot.window.as_str())
            .into_iter()
            .find(|(id, ..)| id.as_str() == key)
            .map(|(_, top, left, width)| (top, left, width))
            .unwrap_or_else(|| panic!("row {key} is placed"))
    }

    fn row_centre(shot: &mut Shot, key: &str) -> Point<Pixels> {
        let (top, left, width) = placed(shot, key);
        let height = ardia_theme::layout::sidebar::row_height();
        gpui::point(gpui::px(left + width / 2.0), gpui::px(top + height / 2.0))
    }

    fn chip_centre(shot: &mut Shot, split_key: &str, index: usize, panes: usize) -> Point<Pixels> {
        let (top, left, width) = placed(shot, split_key);
        let inset = 4.0;
        let gap = 4.0;
        let chip = (width - inset * 2.0 - gap * (panes as f32 - 1.0)) / panes as f32;
        let height = ardia_theme::layout::sidebar::row_height();
        gpui::point(
            gpui::px(left + inset + index as f32 * (chip + gap) + chip / 2.0),
            gpui::px(top + height / 2.0),
        )
    }

    fn nudge(at: Point<Pixels>, x: f32, y: f32) -> Point<Pixels> {
        gpui::point(at.x + gpui::px(x), at.y + gpui::px(y))
    }

    fn path(from: Point<Pixels>, to: Point<Pixels>, steps: usize) -> Vec<Step> {
        (1..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                Step::Move(gpui::point(
                    from.x + (to.x - from.x) * t,
                    from.y + (to.y - from.y) * t,
                ))
            })
            .collect()
    }

    fn film_holding_a_tab_on_another() {
        let mut tabs: Vec<TabId> = Vec::new();
        let mut shot = Shot::open(|host, window| tabs = titled_tabs(host, window, 6));
        shot.act(Action::ActivateTab {
            tab: tabs[4].clone(),
        });
        let from = row_centre(&mut shot, tabs[5].as_str());
        let onto = row_centre(&mut shot, tabs[1].as_str());
        let lifted = nudge(from, 0.0, -12.0);
        let mut steps = vec![Step::Down(from), Step::Move(lifted)];
        steps.extend(path(lifted, onto, 8));
        steps.push(Step::Wait(6));
        steps.push(Step::Wait(12));
        steps.push(Step::Move(nudge(onto, 1.0, 0.0)));
        steps.push(Step::Wait(6));
        steps.push(Step::Up(nudge(onto, 1.0, 0.0)));
        steps.push(Step::Wait(14));
        drive(&mut shot, "hold-on-tab", steps, 220, 420);
    }

    fn film_a_row_dropped_under_a_pinned_group() {
        let mut tabs: Vec<TabId> = Vec::new();
        let mut shot = Shot::open(|host, window| tabs = titled_tabs(host, window, 5));
        shot.act(Action::GroupTabs {
            tabs: vec![tabs[0].clone(), tabs[1].clone()],
            name: "Work".into(),
            pinned: true,
        });
        shot.act(Action::ActivateTab {
            tab: tabs[3].clone(),
        });
        let last = row_centre(&mut shot, tabs[1].as_str());
        let from = row_centre(&mut shot, tabs[4].as_str());
        let list_top = ardia_ui::sidebar::list_motion::row_frames(shot.window.as_str())
            .into_iter()
            .filter(|(id, ..)| *id != tabs[0] && *id != tabs[1] && !id.as_str().starts_with('~'))
            .map(|(_, top, ..)| top)
            .fold(f32::MAX, f32::min);
        let under = gpui::point(last.x, gpui::px(list_top - 8.0));
        let lifted = nudge(from, 0.0, -12.0);
        let mut steps = vec![Step::Down(from), Step::Move(lifted)];
        steps.extend(path(lifted, under, 16));
        steps.push(Step::Wait(10));
        steps.push(Step::Up(under));
        steps.push(Step::Wait(14));
        drive(&mut shot, "drop-under-pinned-group", steps, 220, 420);
    }

    fn split_film_stage() -> (Shot, Vec<TabId>, String) {
        let mut tabs: Vec<TabId> = Vec::new();
        let mut shot = Shot::open(|host, window| tabs = titled_tabs(host, window, 6));
        shot.act(Action::SplitTabs {
            tabs: vec![tabs[1].clone(), tabs[2].clone()],
            orientation: ardia_state::model::Orientation::Horizontal,
        });
        shot.act(Action::ActivateTab {
            tab: tabs[4].clone(),
        });
        let split = shot
            .host
            .store()
            .snapshot()
            .split_of(tabs[1].as_str())
            .map(|s| format!("~split:{}", s.id.as_str()))
            .expect("the split");
        (shot, tabs, split)
    }

    fn shoot_the_tab_switcher_over_a_split() {
        let mut tabs: Vec<TabId> = Vec::new();
        let mut shot = Shot::open(|host, window| tabs = titled_tabs(host, window, 4));
        shot.act(Action::UpdateSettings {
            patch: SettingsPatch::new()
                .set("tabSwitcherOrder", "recent")
                .set("tabSwitcherView", "thumbnails"),
            from_sync: false,
        });
        shot.act(Action::SplitTabs {
            tabs: vec![tabs[1].clone(), tabs[2].clone()],
            orientation: ardia_state::model::Orientation::Horizontal,
        });
        for tab in [&tabs[3], &tabs[0], &tabs[1], &tabs[2]] {
            shot.act(Action::ActivateTab { tab: tab.clone() });
        }
        shot.cx
            .update_window(shot.handle, |_, window, cx| {
                window.dispatch_event(
                    PlatformInput::KeyDown(gpui::KeyDownEvent {
                        keystroke: gpui::Keystroke::parse("ctrl-tab").expect("a keystroke"),
                        is_held: false,
                        prefer_character_input: false,
                    }),
                    cx,
                );
            })
            .expect("the window is open");
        shot.settle();
        assert!(
            ardia_ui::sidebar::tab_switcher::is_open(shot.window.as_str()),
            "the switcher stays open while its keys are held"
        );
        shot.save("tab-switcher-split", 0, 2000);
    }

    fn key(shot: &mut Shot, keys: &'static str) {
        shot.cx
            .update_window(shot.handle, |_, window, cx| {
                window.dispatch_event(
                    PlatformInput::KeyDown(gpui::KeyDownEvent {
                        keystroke: gpui::Keystroke::parse(keys).expect("a keystroke"),
                        is_held: false,
                        prefer_character_input: false,
                    }),
                    cx,
                );
            })
            .expect("the window is open");
        shot.settle();
    }

    fn shoot_the_copy_url_hint_after_copying_the_address() {
        let layouts = [
            ("toolbar", None, "toolbar"),
            ("sidebar", None, "sidebar"),
            ("sidebar-auto-hide", Some("autoHideTabs"), "sidebar"),
            ("minimalism", Some("minimalismMode"), "toolbar"),
        ];
        for (layout, flag, address_bar) in layouts {
            for look in ["light", "dark"] {
                shoot_the_copy_url_hint_in(layout, flag, address_bar, look);
            }
        }
    }

    fn shoot_the_copy_url_hint_in(layout: &str, flag: Option<&str>, address_bar: &str, look: &str) {
        let mut shot = Shot::open(|host, _| {
            let mut patch = SettingsPatch::new()
                .set("appearance", look)
                .set("addressBar", address_bar);
            if let Some(setting) = flag {
                patch = patch.set(setting, true);
            }
            host.dispatch(Action::UpdateSettings {
                patch,
                from_sync: false,
            });
        });
        key(&mut shot, "cmd-l");
        key(&mut shot, "cmd-c");
        key(&mut shot, "escape");
        for _ in 0..10 {
            shot.cx.advance_clock(std::time::Duration::from_millis(100));
            shot.settle();
        }
        assert!(
            shot.cx
                .update_window(shot.handle, |_, window, _| window
                    .debug_bounds("toast-keys")
                    .is_some())
                .expect("the window is open"),
            "the hint's keycap is drawn in the {layout} layout"
        );
        shot.save(&format!("copy-url-hint-{layout}-{look}"), 0, 2000);
    }

    fn film_the_copy_url_hint_arriving() {
        for look in ["light", "dark"] {
            let mut shot = Shot::open(|host, _| {
                host.dispatch(Action::UpdateSettings {
                    patch: SettingsPatch::new().set("appearance", look),
                    from_sync: false,
                });
            });
            key(&mut shot, "cmd-l");
            key(&mut shot, "cmd-c");
            let frame = std::time::Duration::from_micros(16_667);
            ardia_ui::sidebar::motion_clock::step_by_hand();
            key(&mut shot, "escape");
            for n in 0..48 {
                save_toast_frame(&mut shot, &format!("copy-url-hint-film-{look}"), n);
                ardia_ui::sidebar::motion_clock::advance(frame);
            }
            ardia_ui::sidebar::motion_clock::run_freely();
        }
    }

    fn save_toast_frame(shot: &mut Shot, name: &str, n: usize) {
        shot.cx
            .update_window(shot.handle, |_, window, _| window.refresh())
            .expect("the window is open");
        shot.cx.run_until_parked();
        let image = shot
            .cx
            .capture_screenshot(shot.handle)
            .expect("an offscreen render");
        let (viewport, toasts) = shot
            .cx
            .update_window(shot.handle, |_, window, _| {
                (
                    f32::from(window.viewport_size().width),
                    window.debug_bounds("toasts"),
                )
            })
            .expect("the window is open");
        let toasts = toasts.expect("the hint's layer is drawn");
        let scale = image.width() as f32 / viewport;
        let centre = f32::from(toasts.center().x);
        let (width, height) = (520.0, 90.0);
        let left = ((centre - width / 2.0).max(0.0) * scale) as u32;
        let top = ((f32::from(toasts.origin.y) - 20.0).max(0.0) * scale) as u32;
        let w = ((width * scale) as u32).min(image.width() - left);
        let h = ((height * scale) as u32).min(image.height() - top);
        let crop = image::imageops::crop_imm(&image, left, top, w, h).to_image();
        let dir = PathBuf::from(
            std::env::var("ARDIA_SHOTS").unwrap_or_else(|_| "/tmp/ardia-shots".into()),
        );
        std::fs::create_dir_all(&dir).expect("the shots folder");
        crop.save(dir.join(format!("{name}-{n:02}.png")))
            .expect("the png is written");
    }

    fn film_a_split_pane_reordered() {
        let (mut shot, _, split) = split_film_stage();
        let a = chip_centre(&mut shot, &split, 0, 2);
        let b = chip_centre(&mut shot, &split, 1, 2);
        let lifted = nudge(a, 14.0, 0.0);
        let mut steps = vec![Step::Down(a), Step::Move(lifted)];
        steps.extend(path(lifted, b, 8));
        steps.push(Step::Wait(8));
        steps.push(Step::Up(b));
        steps.push(Step::Wait(10));
        drive(&mut shot, "split-pane-reorder", steps, 220, 420);
    }

    fn film_a_split_pane_dragged_out() {
        let (mut shot, tabs, split) = split_film_stage();
        let a = chip_centre(&mut shot, &split, 0, 2);
        let onto = nudge(row_centre(&mut shot, tabs[4].as_str()), 0.0, 8.0);
        let lifted = nudge(a, 0.0, 14.0);
        let mut steps = vec![Step::Down(a), Step::Move(lifted)];
        steps.extend(path(lifted, onto, 10));
        steps.push(Step::Wait(8));
        steps.push(Step::Up(onto));
        steps.push(Step::Wait(14));
        drive(&mut shot, "split-pane-drag-out", steps, 220, 420);
    }

    fn bounds_of(shot: &mut Shot, selector: &str) -> gpui::Bounds<Pixels> {
        shot.settle();
        shot.cx
            .update_window(shot.handle, |_, window, _| window.debug_bounds(selector))
            .expect("the window is open")
            .unwrap_or_else(|| panic!("{selector} is drawn"))
    }

    fn film_a_top_app_dragged_into_split_view() {
        let mut tabs: Vec<TabId> = Vec::new();
        let mut shot = Shot::open(|host, window| tabs = titled_tabs(host, window, 4));
        shot.act(Action::SetPin {
            tab: tabs[0].clone(),
            pin: Some(ardia_state::model::TabPin::TILE),
        });
        shot.act(Action::ActivateTab {
            tab: tabs[2].clone(),
        });
        let tile = bounds_of(&mut shot, &format!("tile:{}", tabs[0].as_str())).center();
        let page = bounds_of(&mut shot, "page");
        let edge = gpui::point(
            page.origin.x + page.size.width - gpui::px(40.0),
            page.center().y,
        );
        let lifted = nudge(tile, 12.0, 8.0);
        let mut steps = vec![Step::Down(tile), Step::Move(lifted)];
        steps.extend(path(lifted, edge, 16));
        steps.push(Step::Wait(10));
        steps.push(Step::Up(edge));
        steps.push(Step::Wait(30));
        let width = f32::from(page.origin.x + page.size.width) as u32;
        let height = f32::from(page.origin.y + page.size.height) as u32;
        drive(&mut shot, "top-app-split", steps, width, height);
    }

    fn film_a_top_app_held_on_a_sidebar_tab() {
        let mut tabs: Vec<TabId> = Vec::new();
        let mut shot = Shot::open(|host, window| {
            tabs = titled_tabs(host, window, 4);
            host.dispatch(Action::UpdateSettings {
                patch: SettingsPatch::new().set("tabHold", "split"),
                from_sync: false,
            });
        });
        shot.act(Action::SetPin {
            tab: tabs[0].clone(),
            pin: Some(ardia_state::model::TabPin::TILE),
        });
        shot.act(Action::ActivateTab {
            tab: tabs[2].clone(),
        });
        let tile = bounds_of(&mut shot, &format!("tile:{}", tabs[0].as_str())).center();
        let (top, left, width) = placed(&mut shot, tabs[2].as_str());
        let height = ardia_theme::layout::sidebar::row_height();
        let right = gpui::point(gpui::px(left + width * 0.75), gpui::px(top + height / 2.0));
        let lifted = nudge(tile, 0.0, 12.0);
        let mut steps = vec![Step::Down(tile), Step::Move(lifted)];
        steps.extend(path(lifted, right, 12));
        steps.push(Step::Wait(24));
        steps.push(Step::Move(nudge(right, 1.0, 0.0)));
        steps.push(Step::Wait(4));
        steps.push(Step::Up(nudge(right, 1.0, 0.0)));
        steps.push(Step::Wait(30));
        let page = bounds_of(&mut shot, "page");
        let width = f32::from(page.origin.x + page.size.width) as u32;
        let height = f32::from(page.origin.y + page.size.height) as u32;
        drive(&mut shot, "top-app-sidebar-split", steps, width, height);
    }

    fn film_a_pinned_folder_opening() {
        let mut tabs: Vec<TabId> = Vec::new();
        let mut shot = Shot::open(|host, window| tabs = titled_tabs(host, window, 6));
        for tab in &tabs[..4] {
            shot.act(Action::SetPin {
                tab: tab.clone(),
                pin: Some(ardia_state::model::TabPin::TILE),
            });
        }
        shot.act(Action::AddToTileFolder {
            tabs: tabs[1..4].to_vec(),
            onto: tabs[0].clone(),
            before: None,
        });
        shot.act(Action::ActivateTab {
            tab: tabs[5].clone(),
        });
        let (top, left, width) = placed(&mut shot, tabs[4].as_str());
        let tile = gpui::point(gpui::px(left + width / 2.0), gpui::px(top - 76.0));
        let steps = vec![
            Step::Move(tile),
            Step::Wait(4),
            Step::Down(tile),
            Step::Wait(3),
            Step::Up(tile),
            Step::Wait(14),
        ];
        drive(&mut shot, "pinned-folder-open", steps, 260, 420);
    }

    fn shoot_split_top_apps() {
        for appearance in ["light", "dark"] {
            let mut tabs: Vec<TabId> = Vec::new();
            let mut shot = Shot::open(|host, window| {
                host.dispatch(Action::UpdateSettings {
                    patch: SettingsPatch::new().set("appearance", appearance),
                    from_sync: false,
                });
                for (url, title) in [
                    ("https://mail.example/", "Mail"),
                    ("https://chat.example/a", "Chat"),
                    ("https://chat.example/b", "Chat"),
                    ("https://notes.example/", "Notes"),
                ] {
                    let tab = host
                        .store()
                        .dispatch(Action::NewTab {
                            window: window.clone(),
                            tab: NewTab {
                                url: Some(url.into()),
                                ..NewTab::default()
                            },
                        })
                        .expect("a new tab")
                        .tab
                        .expect("a tab id");
                    host.dispatch(Action::UpdatePage {
                        tab: tab.clone(),
                        update: ardia_state::actions::PageUpdate {
                            title: Some(title.into()),
                            ..Default::default()
                        },
                    });
                    tabs.push(tab);
                }
            });
            for tab in &tabs[..3] {
                shot.act(Action::SetPin {
                    tab: tab.clone(),
                    pin: Some(ardia_state::model::TabPin::TILE),
                });
            }
            shot.act(Action::SplitTabs {
                tabs: vec![tabs[1].clone(), tabs[2].clone()],
                orientation: ardia_state::model::Orientation::Horizontal,
            });
            for (focus, label) in [(1, "left-focused"), (2, "right-focused"), (3, "other-page")] {
                shot.act(Action::ActivateTab {
                    tab: tabs[focus].clone(),
                });
                shot.save(&format!("split-top-apps-{appearance}-{label}"), 0, 240);
            }
        }
    }

    fn shoot_grouping_across_a_nested_group() {
        let mut shot = Shot::open(|host, window| {
            let tabs = titled_tabs(host, window, 4);
            let group = |tabs: Vec<TabId>, name: &str| {
                host.dispatch(Action::GroupTabs {
                    tabs,
                    name: name.into(),
                    pinned: false,
                });
            };
            group(tabs[..3].to_vec(), "Work");
            group(vec![tabs[0].clone(), tabs[1].clone()], "Inner");
            group(vec![tabs[1].clone(), tabs[2].clone()], "Picked");
        });
        shot.settle();
        shot.save("nested-group", 0, 420);
    }

    fn shoot_the_sidebar_edge_double_clicked_under_a_theme_width() {
        let mut problems = Vec::new();
        let look = ardia_theme::theme_look::parse_look(
            "wide.json",
            serde_json::json!({"metrics": {"sidebarWidth": 236}})
                .as_object()
                .expect("an object"),
            &mut problems,
        );
        assert!(problems.is_empty(), "{problems:?}");
        ardia_theme::theme_look::set_active_look(look);
        let mut shot = Shot::open(|host, window| {
            titled_tabs(host, window, 5);
            host.dispatch(Action::UpdateSettings {
                patch: SettingsPatch::new().set("sidebarWidth", 320.0),
                from_sync: false,
            });
        });
        let name = "sidebar-theme-width-reset";
        shot.film_frame(name, 0, 560, 360);
        let edge = bounds_of(&mut shot, "sidebar-resize").center();
        mouse(
            &mut shot,
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: edge,
                modifiers: Modifiers::none(),
                click_count: 2,
                first_mouse: false,
            }),
        );
        mouse(
            &mut shot,
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: edge,
                modifiers: Modifiers::none(),
                click_count: 2,
            }),
        );
        shot.settle();
        shot.film_frame(name, 1, 560, 360);
        eprintln!(
            "{name}: sidebarWidth {}",
            shot.host.store().snapshot().settings.sidebar_width
        );
        ardia_theme::theme_look::set_active_look(None);
    }

    fn shoot_the_selected_row_resting_and_lifted_in_dark_green() {
        let mut tabs: Vec<TabId> = Vec::new();
        let mut shot = Shot::open(|host, window| {
            tabs = titled_tabs(host, window, 7);
            let profile = host
                .store()
                .snapshot()
                .window(window.as_str())
                .map(|w| w.profile_id.clone())
                .expect("the window's profile");
            host.dispatch(Action::UpdateProfile {
                profile,
                patch: ardia_state::ProfilePatch {
                    color: Some(ardia_theme::ProfileColor::Green),
                    ..Default::default()
                },
            });
        });
        shot.act(Action::ActivateTab {
            tab: tabs[3].clone(),
        });
        shot.film_frame("selected-row-dark-green", 0, 200, 420);
        let from = row_centre(&mut shot, tabs[3].as_str());
        let steps = vec![
            Step::Down(from),
            Step::Move(nudge(from, 0.0, 4.0)),
            Step::Move(nudge(from, 0.0, 8.0)),
            Step::Move(nudge(from, 0.0, 12.0)),
            Step::Wait(24),
        ];
        drive(&mut shot, "lifted-row-dark-green", steps, 200, 420);
        mouse(
            &mut shot,
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: nudge(from, 0.0, 12.0),
                modifiers: Modifiers::none(),
                click_count: 1,
            }),
        );
    }

    fn shoot_the_auto_hide_tabs_row_in_settings() {
        for dark in [false, true] {
            let platform = gpui_platform::current_platform(true);
            let mut cx = HeadlessAppContext::with_platform(
                platform.text_system(),
                Arc::new(()),
                gpui_platform::current_headless_renderer,
            );
            cx.update(bind_global_keybindings);
            let host = MockUiHost::fresh();
            host.open_window(WindowKind::Main, Some("https://example.com/docs/start"))
                .expect("a window");
            host.dispatch(Action::UpdateSettings {
                patch: SettingsPatch::new().set("appearance", if dark { "dark" } else { "light" }),
                from_sync: false,
            });
            let shared: Arc<dyn UiHost> = host.clone();
            let handle = cx
                .update(|cx| {
                    ardia_ui::settings::request_pane(ardia_ui::settings::rows::Pane::Tabs, cx);
                    ardia_ui::open_settings_window(shared, cx)
                })
                .expect("settings open");
            let mut shot = Shot {
                cx,
                host,
                window: WindowId::new("settings"),
                handle,
            };
            shot.settle();
            shot.save(
                if dark {
                    "settings-tabs-auto-hide-dark"
                } else {
                    "settings-tabs-auto-hide-light"
                },
                0,
                420,
            );
        }
    }

    fn settings_shot(language: &str, pane: ardia_ui::settings::rows::Pane) -> Shot {
        let platform = gpui_platform::current_platform(true);
        let mut cx = HeadlessAppContext::with_platform(
            platform.text_system(),
            Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        cx.update(bind_global_keybindings);
        let host = MockUiHost::fresh();
        host.open_window(WindowKind::Main, Some("https://example.com/docs/start"))
            .expect("a window");
        host.dispatch(Action::UpdateSettings {
            patch: SettingsPatch::new()
                .set("appearance", "light")
                .set("language", language),
            from_sync: false,
        });
        let shared: Arc<dyn UiHost> = host.clone();
        let handle = cx
            .update(|cx| {
                ardia_ui::settings::request_pane(pane, cx);
                ardia_ui::open_settings_window(shared, cx)
            })
            .expect("settings open");
        let mut shot = Shot {
            cx,
            host,
            window: WindowId::new("settings"),
            handle,
        };
        shot.settle();
        shot
    }

    fn reveal(shot: &mut Shot, selector: &str) -> (u32, u32) {
        let bounds = |shot: &mut Shot, selector: &str| {
            shot.cx
                .update_window(shot.handle, |_, window, _| window.debug_bounds(selector))
                .expect("the window is open")
        };
        for _ in 0..16 {
            let viewport = bounds(shot, "settings-card").expect("the settings card");
            let target = bounds(shot, selector);
            if target.is_some_and(|t| {
                t.origin.y >= viewport.origin.y
                    && t.origin.y + t.size.height <= viewport.origin.y + viewport.size.height
            }) {
                break;
            }
            let center = viewport.center();
            shot.cx
                .update_window(shot.handle, |_, window, cx| {
                    window.dispatch_event(
                        PlatformInput::Scroll(gpui::ScrollEvent {
                            position: center,
                            delta: gpui::ScrollDelta::Pixels(Point {
                                x: Pixels::from(0.0),
                                y: Pixels::from(-300.0),
                            }),
                            ..Default::default()
                        }),
                        cx,
                    );
                })
                .expect("the window is open");
            shot.settle();
        }
        let target = bounds(shot, selector).expect("the row is drawn");
        let top = (f32::from(target.origin.y) - 90.0).max(0.0) as u32;
        (top, f32::from(target.size.height) as u32 + 240)
    }

    const CONTAINER_PAGES: [(&str, &str, Option<usize>); 5] = [
        ("https://mail.example.com/", "Work Inbox", Some(1)),
        ("https://bank.example.com/", "Checking Account", Some(2)),
        ("https://shop.example.com/", "Shopping Cart", Some(3)),
        ("https://docs.example.com/", "Team Docs", None),
        ("https://home.example.com/", "Family Photos", Some(0)),
    ];

    fn container_tabs(host: &MockUiHost, window: &WindowId) {
        let snapshot = host.store().snapshot();
        let profile = snapshot
            .window(window.as_str())
            .map(|w| w.profile_id.clone())
            .expect("the window's profile");
        let containers: Vec<ardia_state::ContainerId> = snapshot
            .profile(profile.as_str())
            .map(|p| p.containers.iter().map(|c| c.id.clone()).collect())
            .unwrap_or_default();
        for (url, title, container) in CONTAINER_PAGES {
            let tab = host
                .store()
                .dispatch(Action::NewTab {
                    window: window.clone(),
                    tab: NewTab {
                        url: Some(url.into()),
                        ..NewTab::default()
                    },
                })
                .expect("a new tab")
                .tab
                .expect("its id");
            host.dispatch(Action::UpdatePage {
                tab: tab.clone(),
                update: ardia_state::actions::PageUpdate {
                    title: Some(title.into()),
                    ..Default::default()
                },
            });
            if let Some(index) = container {
                host.dispatch(Action::MoveTabToContainer {
                    tab,
                    container: containers.get(index).cloned(),
                });
            }
        }
    }

    fn shoot_tab_containers() {
        for appearance in ["light", "dark"] {
            for indicator in ["tint", "lines", "glossy"] {
                for (layout, name, height) in [
                    (TabLayout::Sidebar, "vertical", 420),
                    (TabLayout::Top, "horizontal", 60),
                ] {
                    let mut shot = Shot::open(|host, window| {
                        host.dispatch(Action::UpdateSettings {
                            patch: SettingsPatch::new()
                                .set("appearance", appearance)
                                .set("containerIndicator", indicator),
                            from_sync: false,
                        });
                        host.dispatch(Action::SetTabLayout {
                            window: Some(window.clone()),
                            layout,
                        });
                        container_tabs(host, window);
                    });
                    shot.save(
                        &format!("tab-containers-{name}-{appearance}-{indicator}"),
                        0,
                        height,
                    );
                }
            }
            let mut shot = settings_shot("en", ardia_ui::settings::rows::Pane::Profiles);
            shot.act(Action::UpdateSettings {
                patch: SettingsPatch::new().set("appearance", appearance),
                from_sync: false,
            });
            let (top, height) = reveal(&mut shot, "setting:profiles.containers");
            shot.save(&format!("settings-containers-{appearance}"), top, height);
        }
    }

    fn shoot_the_save_passwords_note_in_settings() {
        use ardia_ui::settings::data::SettingsQuery;
        use ardia_ui::settings::rows::Pane;
        for appearance in ["light", "dark"] {
            let platform = gpui_platform::current_platform(true);
            let mut cx = HeadlessAppContext::with_platform(
                platform.text_system(),
                Arc::new(()),
                gpui_platform::current_headless_renderer,
            );
            cx.update(bind_global_keybindings);
            let host = MockUiHost::fresh();
            host.open_window(WindowKind::Main, Some("https://example.com/docs/start"))
                .expect("a window");
            host.dispatch(Action::UpdateSettings {
                patch: SettingsPatch::new().set("appearance", appearance),
                from_sync: false,
            });
            let profile = ardia_state::ProfileId::from(
                host.store().snapshot().settings.default_profile_id.clone(),
            );
            host.set_profile_flags(
                profile.clone(),
                ardia_ui::ProfileFlags {
                    passwords_offered: false,
                    ..ardia_ui::ProfileFlags::default()
                },
            );
            host.set_settings_value(
                SettingsQuery::Extensions(profile),
                serde_json::json!({"extensions": [{"id": "icloud", "name": "iCloud Passwords",
                    "enabled": true, "permissions": [
                        "Communicate with cooperating native applications",
                        ardia_state::extension_rules::PRIVACY_WARNING],
                    "apis": ["nativeMessaging", "privacy"]}]}),
            );
            let shared: Arc<dyn UiHost> = host.clone();
            let handle = cx
                .update(|cx| {
                    ardia_ui::settings::request_pane(Pane::Profiles, cx);
                    ardia_ui::open_settings_window(shared, cx)
                })
                .expect("settings open");
            let mut shot = Shot {
                cx,
                host,
                window: WindowId::new("settings"),
                handle,
            };
            shot.settle();
            shot.cx
                .update_window(shot.handle, |root, _, cx| {
                    let view = root
                        .downcast::<ardia_ui::settings::SettingsWindowView>()
                        .expect("the settings view");
                    view.update(cx, |view, cx| {
                        view.reveal("profiles.offerToSavePasswords", cx)
                    });
                })
                .expect("the window is open");
            shot.settle();
            shot.save(&format!("settings-save-passwords-{appearance}"), 0, 2000);
        }
    }

    fn plugins_host(host: &MockUiHost) {
        use ardia_ui::host::{OfficialPlugin, OfficialPluginState, PluginDetail, PluginLine};
        use ardia_ui::plugins::disclosure::{
            AccessDisclosure, AccessItem, AccessToggle, Blast, ToggleState,
        };
        let path_line = "Puts the ardia command on your PATH so terminals, scripts and agents can run it even while Ardia is closed";
        host.set_official_plugins(
            Some(vec![OfficialPlugin {
                name: "cli".into(),
                title: "Command Line".into(),
                blurb: "Drive Ardia from your terminal or an agent.".into(),
                icon: "terminal.fill".into(),
                state: OfficialPluginState::Installed,
                version: Some("0.9.0".into()),
                update: None,
                example: Some("ardia tabs".into()),
            }]),
            None,
        );
        host.set_plugin_details(vec![
            PluginDetail {
                name: "cli".into(),
                title: "Command Line".into(),
                version: Some("0.9.0".into()),
                description: "Drive Ardia from your terminal or an agent.".into(),
                loads: true,
                official: true,
                programs: vec!["ardia".into()],
                consent: vec![
                    PluginLine {
                        icon: "terminal".into(),
                        text: "Ardia control: the ardia command and programs you let in can use every tab and page, your signed-in sites, and uploads and downloads".into(),
                    },
                    PluginLine {
                        icon: "terminal".into(),
                        text: format!("Subprocesses: {path_line}"),
                    },
                ],
                removable: true,
                ..PluginDetail::default()
            },
            PluginDetail {
                name: "tab-notes".into(),
                title: "Tab Notes".into(),
                version: Some("1.2.0".into()),
                description: "Notes for each tab, in a side panel.".into(),
                loads: true,
                active: true,
                enabled: true,
                status: Some("Running".into()),
                consent: vec![PluginLine {
                    icon: "macwindow".into(),
                    text: "Browser & Tabs: Tabs, layouts and live tab events".into(),
                }],
                removable: true,
                ..PluginDetail::default()
            },
        ]);
        host.set_plugin_programs(vec![ardia_ui::plugins::model::PluginPrograms {
            plugin: "cli".into(),
            title: "Command Line".into(),
            programs: vec!["ardia".into()],
            status: ardia_ui::plugins::model::ProgramsStatus::Linked {
                linked: vec!["ardia".into()],
                refused: vec![],
                bin_dir: "~/.local/bin".into(),
            },
        }]);
        host.set_access_disclosures(vec![AccessDisclosure {
            id: "cli".into(),
            title: "Command Line".into(),
            version: "0.9.0".into(),
            description: "Drive Ardia from your terminal or an agent.".into(),
            items: vec![AccessItem {
                blast: Blast::Subprocesses,
                detail: path_line.into(),
            }],
            toggles: vec![ToggleState {
                toggle: AccessToggle::Enabled,
                on: false,
                available: true,
            }],
            ..AccessDisclosure::default()
        }]);
    }

    fn shoot_the_plugins_settings() {
        use ardia_ui::settings::rows::Pane;
        let open = |pane: Pane, look: &str| {
            let platform = gpui_platform::current_platform(true);
            let mut cx = HeadlessAppContext::with_platform(
                platform.text_system(),
                Arc::new(()),
                gpui_platform::current_headless_renderer,
            );
            cx.update(bind_global_keybindings);
            let host = MockUiHost::fresh();
            host.open_window(WindowKind::Main, Some("https://example.com/docs/start"))
                .expect("a window");
            host.dispatch(Action::UpdateSettings {
                patch: SettingsPatch::new().set("appearance", look),
                from_sync: false,
            });
            plugins_host(&host);
            let shared: Arc<dyn UiHost> = host.clone();
            let handle = cx
                .update(|cx| {
                    ardia_ui::settings::request_pane(pane, cx);
                    ardia_ui::open_settings_window(shared, cx)
                })
                .expect("settings open");
            let mut shot = Shot {
                cx,
                host,
                window: WindowId::new("settings"),
                handle,
            };
            shot.settle();
            shot
        };
        for look in ["light", "dark"] {
            let mut list = open(Pane::Plugins, look);
            list.save(&format!("settings-plugins-list-{look}"), 0, 2000);
            let row = list
                .cx
                .update_window(list.handle, |_, window, _| {
                    window.debug_bounds("official:cli")
                })
                .expect("the window is open")
                .expect("the Command Line row");
            press(
                &mut list,
                Point {
                    x: row.origin.x + Pixels::from(120.0),
                    y: row.center().y,
                },
            );
            list.save(&format!("settings-plugins-command-line-{look}"), 0, 2000);
            let mut advanced = open(Pane::Advanced, look);
            advanced
                .cx
                .update_window(advanced.handle, |root, _, cx| {
                    let view = root
                        .downcast::<ardia_ui::settings::SettingsWindowView>()
                        .expect("the settings view");
                    view.update(cx, |view, cx| view.reveal("advanced.automationRules", cx));
                })
                .expect("the window is open");
            advanced.settle();
            advanced.save(&format!("settings-advanced-automation-{look}"), 0, 2000);
        }
    }

    fn shoot_the_control_pill() {
        for look in ["light", "dark"] {
            let mut shot = Shot::open(|host, _| {
                host.dispatch(Action::UpdateSettings {
                    patch: SettingsPatch::new().set("appearance", look),
                    from_sync: false,
                });
                host.stage(|staged| {
                    staged.program_control =
                        Some(ardia_ui::window::page_overlays::ProgramControl {
                            connected: true,
                            runs: 1,
                            caller: Some(ardia_ui::window::page_overlays::ControlCaller {
                                name: "Claude Code".into(),
                                app: None,
                            }),
                            hidden: false,
                        });
                });
            });
            shot.settle();
            shot.save(&format!("control-pill-{look}"), 0, 2000);
        }
    }

    fn shoot_settings_in_each_language() {
        use ardia_ui::settings::rows::Pane;
        for (language, query) in [("en", "downloads"), ("zh-Hans", "下载")] {
            for (pane, name) in [(Pane::General, "general"), (Pane::Tabs, "tabs")] {
                let mut shot = settings_shot(language, pane);
                shot.save(&format!("settings-{name}-{language}"), 0, 2000);
            }
            let mut shot = settings_shot(language, Pane::General);
            shot.cx
                .update_window(shot.handle, |root, _, cx| {
                    let view = root
                        .downcast::<ardia_ui::settings::SettingsWindowView>()
                        .expect("the settings view");
                    view.update(cx, |view, cx| view.search_for(query, cx));
                })
                .expect("the window is open");
            shot.settle();
            shot.save(&format!("settings-search-{language}"), 0, 2000);
        }
        ardia_ui::i18n::set(ardia_ui::i18n::Locale::English);
    }

    fn shoot_the_browser_window_in_each_language() {
        for language in ["en", "zh-Hans"] {
            let mut shot = Shot::open(|host, window| {
                host.dispatch(Action::UpdateSettings {
                    patch: SettingsPatch::new()
                        .set("appearance", "light")
                        .set("language", language),
                    from_sync: false,
                });
                for url in ["https://example.com/news", "https://example.org/mail"] {
                    host.store()
                        .dispatch(Action::NewTab {
                            window: window.clone(),
                            tab: NewTab {
                                url: Some(url.to_owned()),
                                ..NewTab::default()
                            },
                        })
                        .expect("a new tab");
                }
                host.store()
                    .dispatch(Action::NewTab {
                        window: window.clone(),
                        tab: NewTab::default(),
                    })
                    .expect("a blank tab");
            });
            shot.save(&format!("browser-{language}"), 0, 2000);
        }
        ardia_ui::i18n::set(ardia_ui::i18n::Locale::English);
    }

    fn shoot_sleeping_and_live_tabs_side_by_side() {
        let titles = [
            "Inbox (live)",
            "Quarterly plan (sleeping)",
            "Design review (live)",
            "Release notes (sleeping)",
            "Team calendar (sleeping)",
            "Docs home (live)",
        ];
        for appearance in ["light", "dark"] {
            for (layout, name, width, height) in [
                (TabLayout::Sidebar, "sidebar", 260, 330),
                (TabLayout::Top, "top", 1100, 48),
            ] {
                let mut tabs: Vec<TabId> = Vec::new();
                let mut shot = Shot::open(|host, window| {
                    host.dispatch(Action::SetTabLayout {
                        window: Some(window.clone()),
                        layout,
                    });
                    host.dispatch(Action::UpdateSettings {
                        patch: SettingsPatch::new()
                            .set("appearance", appearance)
                            .set("fadeUnloadedTabs", true)
                            .set("strikeSleepingTabs", false),
                        from_sync: false,
                    });
                    for (n, title) in titles.iter().enumerate() {
                        let tab = host
                            .store()
                            .dispatch(Action::NewTab {
                                window: window.clone(),
                                tab: NewTab {
                                    url: Some(format!("https://sleeping{n}.example/")),
                                    ..NewTab::default()
                                },
                            })
                            .expect("a new tab")
                            .tab;
                        if let Some(tab) = tab {
                            host.dispatch(Action::UpdatePage {
                                tab: tab.clone(),
                                update: ardia_state::actions::PageUpdate {
                                    title: Some((*title).into()),
                                    ..Default::default()
                                },
                            });
                            tabs.push(tab);
                        }
                    }
                });
                shot.act(Action::SleepTabs {
                    tabs: vec![tabs[1].clone(), tabs[3].clone(), tabs[4].clone()],
                });
                shot.film_frame(
                    &format!("sleeping-tabs-{name}-{appearance}"),
                    0,
                    width,
                    height,
                );
            }
        }
    }

    fn shoot_the_theme_editor_hex_field_in_settings() {
        for dark in [false, true] {
            let platform = gpui_platform::current_platform(true);
            let mut cx = HeadlessAppContext::with_platform(
                platform.text_system(),
                Arc::new(()),
                gpui_platform::current_headless_renderer,
            );
            cx.update(bind_global_keybindings);
            let host = MockUiHost::fresh();
            host.open_window(WindowKind::Main, Some("https://example.com/docs/start"))
                .expect("a window");
            host.dispatch(Action::UpdateSettings {
                patch: SettingsPatch::new().set("appearance", if dark { "dark" } else { "light" }),
                from_sync: false,
            });
            let profile = host.store().snapshot().profile_order[0].clone();
            let mut theme =
                ardia_theme::ProfileTheme::starting(ardia_theme::RgbaColor::hex(0x3B82F6));
            theme.look = theme.look.with_stop_color(
                0,
                ardia_theme::ThemeColor::from_rgba(ardia_theme::RgbaColor::hex(0xE0457B)),
            );
            host.dispatch(Action::UpdateProfile {
                profile,
                patch: ardia_state::actions::ProfilePatch {
                    theme: Some(Some(Arc::new(theme))),
                    ..ardia_state::actions::ProfilePatch::default()
                },
            });
            let shared: Arc<dyn UiHost> = host.clone();
            let handle = cx
                .update(|cx| {
                    ardia_ui::settings::request_pane(ardia_ui::settings::rows::Pane::Profiles, cx);
                    ardia_ui::open_settings_window(shared, cx)
                })
                .expect("settings open");
            let mut shot = Shot {
                cx,
                host,
                window: WindowId::new("settings"),
                handle,
            };
            shot.settle();
            let centre = shot
                .cx
                .update_window(handle, |_, window, _| {
                    let size = window.viewport_size();
                    Point::new(size.width * 0.6, size.height * 0.5)
                })
                .expect("the window is open");
            shot.cx
                .update_window(handle, |_, window, cx| {
                    window.dispatch_event(
                        PlatformInput::Scroll(gpui::ScrollEvent {
                            position: centre,
                            delta: gpui::ScrollDelta::Pixels(Point::new(
                                gpui::px(0.),
                                gpui::px(-450.),
                            )),
                            ..gpui::ScrollEvent::default()
                        }),
                        cx,
                    );
                })
                .expect("the window is open");
            shot.settle();
            let height = shot
                .cx
                .update_window(handle, |_, window, _| {
                    f32::from(window.viewport_size().height) as u32
                })
                .expect("the window is open");
            shot.save(
                if dark {
                    "settings-theme-hex-dark"
                } else {
                    "settings-theme-hex-light"
                },
                0,
                height,
            );
        }
    }

    fn press(shot: &mut Shot, at: Point<Pixels>) {
        for input in [
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::none(),
                click_count: 1,
                first_mouse: false,
            }),
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::none(),
                click_count: 1,
            }),
        ] {
            mouse(shot, input);
        }
        shot.settle();
    }

    fn shoot_the_share_sheet_with_and_without_the_native_picker() {
        for look in ["light", "dark"] {
            for native in [false, true] {
                for (index, segment) in [(1usize, "windows"), (2usize, "screen")] {
                    let mut tabs: Vec<TabId> = Vec::new();
                    let mut shot = Shot::open(|host, window| {
                        tabs = titled_tabs(host, window, 1);
                        host.dispatch(Action::UpdateSettings {
                            patch: SettingsPatch::new().set("appearance", look),
                            from_sync: false,
                        });
                        host.set_native_display_picker(native);
                    });
                    shot.host.set_display_request(
                        &tabs[0],
                        ardia_ui::media::share::DisplayRequest {
                            id: format!("shot-{look}-{native}-{segment}"),
                            origin: "https://meet.example".into(),
                            frame_origin: "https://meet.example".into(),
                            audio: Some(ardia_ui::media::share::AudioOffer {
                                tab: true,
                                screen: true,
                                window: Some("application".into()),
                            }),
                            controller: false,
                        },
                    );
                    for _ in 0..10 {
                        shot.cx.advance_clock(std::time::Duration::from_millis(100));
                        shot.settle();
                    }
                    let strip = bounds_of(&mut shot, "share-segments");
                    let third = strip.size.width / 3.0;
                    press(
                        &mut shot,
                        gpui::point(
                            strip.origin.x + third * (index as f32 + 0.5),
                            strip.center().y,
                        ),
                    );
                    let state = if native { "native" } else { "notice" };
                    save_around(
                        &mut shot,
                        &format!("share-{segment}-{state}-{look}"),
                        &["share-picker"],
                    );
                }
            }
        }
    }

    fn shoot_tab_speakers() {
        for (look, surface) in [
            ("light", "row"),
            ("dark", "row"),
            ("light", "strip"),
            ("dark", "strip"),
            ("light", "tile"),
            ("dark", "tile"),
        ] {
            let mut tabs: Vec<TabId> = Vec::new();
            let mut shot = Shot::open(|host, window| {
                tabs = titled_tabs(host, window, 3);
                host.dispatch(Action::UpdateSettings {
                    patch: SettingsPatch::new()
                        .set("appearance", look)
                        .set("showTopAppBadges", true),
                    from_sync: false,
                });
                host.dispatch(Action::SetTabLayout {
                    window: Some(window.clone()),
                    layout: if surface == "strip" {
                        TabLayout::Top
                    } else {
                        TabLayout::Sidebar
                    },
                });
                if surface == "tile" {
                    host.dispatch(Action::SetPin {
                        tab: tabs[0].clone(),
                        pin: Some(ardia_state::model::TabPin::TILE),
                    });
                }
                for tab in &tabs[..2] {
                    host.dispatch(Action::UpdatePage {
                        tab: tab.clone(),
                        update: ardia_state::actions::PageUpdate {
                            audible: Some(true),
                            ..Default::default()
                        },
                    });
                }
            });
            let (width, height) = if surface == "strip" {
                (900, 60)
            } else {
                (260, 300)
            };
            let name = format!("speaker-{surface}-{look}");
            let target = tabs[0].clone();
            let speaker = bounds_of(&mut shot, &format!("{surface}-mute:{target}"));
            shot.pointer(speaker.center());
            shot.film_frame(&name, 0, width, height);
            press(&mut shot, speaker.center());
            shot.pointer(speaker.center());
            shot.film_frame(&name, 1, width, height);
            let state = shot.host.store().snapshot();
            eprintln!(
                "{name}: muted {} selected {}",
                state.tab(target.as_str()).is_some_and(|t| t.muted),
                state
                    .active_tab(shot.window.as_str())
                    .is_some_and(|t| t.id == target)
            );
        }
    }

    struct ShotPanel(&'static str, gpui::Hsla);

    impl gpui::Render for ShotPanel {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            use gpui::{ParentElement, Styled};
            gpui::div()
                .size_full()
                .p(gpui::px(12.0))
                .flex()
                .flex_col()
                .gap(gpui::px(8.0))
                .child(gpui::div().text_size(gpui::px(13.0)).child(self.0))
                .child(
                    gpui::div()
                        .h(gpui::px(48.0))
                        .rounded(gpui::px(8.0))
                        .bg(self.1),
                )
        }
    }

    fn shoot_plugin_chrome_slots_and_docks() {
        use ardia_state::docks::DockEdge;
        use ardia_ui::chrome_slots::{self, Composition, Contribution, DockPanel, SlotId};
        use gpui::{AppContext, IntoElement, ParentElement, Styled};
        let mut shot = Shot::open(|host, window| {
            for n in 0..4 {
                let _ = host.store().dispatch(Action::NewTab {
                    window: window.clone(),
                    tab: NewTab {
                        url: Some(format!("https://example.com/page/{n}")),
                        background: true,
                        ..NewTab::default()
                    },
                });
            }
        });
        shot.save("plugin-chrome-stock", 0, 820);
        let mut handles = Vec::new();
        for (edge, name, color) in [
            (DockEdge::Left, "Files", gpui::hsla(0.58, 0.6, 0.55, 0.5)),
            (DockEdge::Right, "Chat", gpui::hsla(0.75, 0.6, 0.6, 0.5)),
            (DockEdge::Right, "Notes", gpui::hsla(0.12, 0.7, 0.6, 0.5)),
            (DockEdge::Top, "Timeline", gpui::hsla(0.33, 0.5, 0.5, 0.5)),
            (DockEdge::Bottom, "Terminal", gpui::hsla(0.0, 0.0, 0.3, 0.6)),
        ] {
            handles.push(shot.cx.update(|cx| {
                let view = cx.new(|_| ShotPanel(name, color));
                chrome_slots::register_dock_panel(
                    edge,
                    DockPanel {
                        id: name.to_lowercase().into(),
                        title: name.into(),
                        owner: "shots".into(),
                        view: view.into(),
                    },
                    cx,
                )
            }));
        }
        handles.push(shot.cx.update(|cx| {
            chrome_slots::register(
                Contribution::new(
                    "shots",
                    SlotId::SidebarTabRow,
                    Composition::Wrap,
                    |_, inner| {
                        gpui::div()
                            .relative()
                            .children(inner)
                            .child(
                                gpui::div()
                                    .absolute()
                                    .top(gpui::px(12.0))
                                    .right(gpui::px(36.0))
                                    .size(gpui::px(8.0))
                                    .rounded_full()
                                    .bg(gpui::hsla(0.0, 0.8, 0.55, 1.0)),
                            )
                            .into_any_element()
                    },
                ),
                cx,
            )
        }));
        shot.settle();
        shot.save("plugin-chrome-docked", 0, 820);
        let root = shot.cx.update(|cx| {
            chrome_slots::register(
                Contribution::new("shots", SlotId::WindowRoot, Composition::Replace, |_, _| {
                    gpui::div()
                        .size_full()
                        .p(gpui::px(10.0))
                        .flex()
                        .flex_row()
                        .gap(gpui::px(10.0))
                        .bg(gpui::hsla(0.6, 0.15, 0.12, 1.0))
                        .child(gpui::div().w(gpui::px(260.0)).h_full().relative().child(
                            chrome_slots::native_slot(Some(SlotId::SidebarRoot.as_str().into())),
                        ))
                        .child(
                            gpui::div()
                                .flex_1()
                                .h_full()
                                .rounded(gpui::px(12.0))
                                .bg(gpui::hsla(0.6, 0.1, 0.95, 1.0)),
                        )
                        .child(gpui::div().w(gpui::px(320.0)).h_full().child(
                            chrome_slots::native_slot(Some(SlotId::DockRight.as_str().into())),
                        ))
                        .into_any_element()
                }),
                cx,
            )
        });
        shot.settle();
        shot.save("plugin-chrome-root-replaced", 0, 820);
        shot.cx.update(|cx| {
            root.dispose(cx);
            for handle in handles {
                handle.dispose(cx);
            }
        });
        shot.settle();
        shot.save("plugin-chrome-restored", 0, 820);
    }

    struct FooterChip;

    impl gpui::Render for FooterChip {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            use gpui::{ParentElement, Styled};
            gpui::div()
                .h(gpui::px(30.0))
                .mt(gpui::px(5.0))
                .px(gpui::px(10.0))
                .flex()
                .items_center()
                .gap(gpui::px(8.0))
                .rounded(gpui::px(8.0))
                .bg(gpui::hsla(0.0, 0.0, 0.5, 0.14))
                .text_size(gpui::px(12.0))
                .child(
                    gpui::div()
                        .size(gpui::px(8.0))
                        .rounded_full()
                        .bg(gpui::hsla(0.36, 0.65, 0.48, 1.0)),
                )
                .child("Focus timer · 24:59")
        }
    }

    fn save_sidebar_bottom(shot: &mut Shot, name: &str) {
        let image = shot
            .cx
            .capture_screenshot(shot.handle)
            .expect("an offscreen render");
        let viewport = shot
            .cx
            .update_window(shot.handle, |_, window, _| window.viewport_size())
            .expect("the window is open");
        let scale = image.width() as f32 / f32::from(viewport.width);
        let band = 240.0_f32.min(f32::from(viewport.height));
        let w = ((300.0 * scale) as u32).min(image.width());
        let h = ((band * scale) as u32).min(image.height());
        let y = image.height() - h;
        let crop = image::imageops::crop_imm(&image, 0, y, w, h).to_image();
        let dir = PathBuf::from(
            std::env::var("ARDIA_SHOTS").unwrap_or_else(|_| "/tmp/ardia-shots".into()),
        );
        std::fs::create_dir_all(&dir).expect("the shots folder");
        let label = std::env::var("ARDIA_SHOT_LABEL").unwrap_or_else(|_| "now".into());
        let path = dir.join(format!("{name}-{label}.png"));
        crop.save(&path).expect("the png is written");
        eprintln!("wrote {}", path.display());
    }

    fn shoot_a_plugin_in_the_sidebar_footer() {
        use ardia_ui::chrome_slots::{self, Composition, SlotId, view_contribution};
        use gpui::AppContext;
        for (name, color) in [
            ("plugin-sidebar-footer-default", None),
            (
                "plugin-sidebar-footer-green",
                Some(ardia_theme::ProfileColor::Green),
            ),
        ] {
            let mut shot = Shot::open(|host, window| {
                titled_tabs(host, window, 4);
                if let Some(color) = color {
                    let profile = host
                        .store()
                        .snapshot()
                        .window(window.as_str())
                        .map(|w| w.profile_id.clone())
                        .expect("the window's profile");
                    host.dispatch(Action::UpdateProfile {
                        profile,
                        patch: ardia_state::ProfilePatch {
                            color: Some(color),
                            ..Default::default()
                        },
                    });
                }
            });
            let mount = shot.cx.update(|cx| {
                let chip = cx.new(|_| FooterChip);
                chrome_slots::register(
                    view_contribution(
                        "shots",
                        SlotId::SidebarFooter,
                        Composition::Append,
                        chip.into(),
                    ),
                    cx,
                )
            });
            shot.settle();
            save_sidebar_bottom(&mut shot, name);
            shot.cx.update(|cx| {
                mount.dispose(cx);
            });
            shot.settle();
        }
    }

    fn save_around(shot: &mut Shot, name: &str, selectors: &[&str]) {
        for _ in 0..10 {
            shot.cx.advance_clock(std::time::Duration::from_millis(100));
            shot.settle();
        }
        let image = shot
            .cx
            .capture_screenshot(shot.handle)
            .expect("an offscreen render");
        let (viewport, found) = shot
            .cx
            .update_window(shot.handle, |_, window, _| {
                (
                    f32::from(window.viewport_size().width),
                    selectors
                        .iter()
                        .filter_map(|selector| window.debug_bounds(selector))
                        .collect::<Vec<_>>(),
                )
            })
            .expect("the window is open");
        let scale = image.width() as f32 / viewport;
        let margin = 16.0;
        let left = found
            .iter()
            .map(|b| f32::from(b.origin.x))
            .fold(f32::MAX, f32::min)
            - margin;
        let top = found
            .iter()
            .map(|b| f32::from(b.origin.y))
            .fold(f32::MAX, f32::min)
            - margin;
        let right = found
            .iter()
            .map(|b| f32::from(b.origin.x + b.size.width))
            .fold(0.0, f32::max)
            + margin;
        let bottom = found
            .iter()
            .map(|b| f32::from(b.origin.y + b.size.height))
            .fold(0.0, f32::max)
            + margin;
        let x = (left.max(0.0) * scale) as u32;
        let y = (top.max(0.0) * scale) as u32;
        let w = (((right - left.max(0.0)) * scale) as u32).min(image.width() - x);
        let h = (((bottom - top.max(0.0)) * scale) as u32).min(image.height() - y);
        let crop = image::imageops::crop_imm(&image, x, y, w, h).to_image();
        let dir = PathBuf::from(
            std::env::var("ARDIA_SHOTS").unwrap_or_else(|_| "/tmp/ardia-shots".into()),
        );
        std::fs::create_dir_all(&dir).expect("the shots folder");
        let label = std::env::var("ARDIA_SHOT_LABEL").unwrap_or_else(|_| "now".into());
        let path = dir.join(format!("{name}-{label}.png"));
        crop.save(&path).expect("the png is written");
        eprintln!("wrote {}", path.display());
    }

    fn shoot_an_extension_popup_before_its_page_paints() {
        for look in ["light", "dark"] {
            let mut shot = Shot::open(|host, window| {
                host.dispatch(Action::UpdateSettings {
                    patch: SettingsPatch::new().set("appearance", look),
                    from_sync: false,
                });
                host.set_extension_popup(
                    window.clone(),
                    Some(ardia_ui::host_data::ExtensionPopupView {
                        extension_id: "popup".into(),
                        name: "Popup".into(),
                        view: None,
                        size: (320.0, 400.0),
                        sized: true,
                    }),
                );
            });
            for (moment, step) in [("rising", 60), ("shown", 600)] {
                shot.cx
                    .advance_clock(std::time::Duration::from_millis(step));
                shot.settle();
                shot.save(&format!("extension-popup-{look}-{moment}"), 0, 480);
            }
        }
    }

    fn shoot_adaptive_dark_mode_in_site_controls() {
        use ardia_ui::site::SitePanel;
        use ardia_ui::site::model::SiteBlocker;
        for (look, sites) in [
            ("light", serde_json::json!({})),
            ("dark", serde_json::json!({})),
            (
                "dark-on-for-site",
                serde_json::json!({"news.example": true}),
            ),
        ] {
            let mut tab = None;
            let mut shot = Shot::open(|host, window| {
                host.dispatch(Action::UpdateSettings {
                    patch: SettingsPatch::new()
                        .set("appearance", if look == "light" { "light" } else { "dark" })
                        .set("adaptiveDarkModeSites", sites.clone()),
                    from_sync: false,
                });
                tab = host
                    .store()
                    .dispatch(Action::NewTab {
                        window: window.clone(),
                        tab: NewTab {
                            url: Some("https://news.example/story".into()),
                            ..NewTab::default()
                        },
                    })
                    .expect("a new tab")
                    .tab;
            });
            let tab = tab.expect("the news tab");
            shot.act(Action::UpdatePage {
                tab: tab.clone(),
                update: ardia_state::actions::PageUpdate {
                    title: Some("A story".into()),
                    ..Default::default()
                },
            });
            shot.host.set_site_panel(
                tab,
                SitePanel {
                    blocker: Some(SiteBlocker {
                        enabled: true,
                        allowed: false,
                    }),
                    ..SitePanel::default()
                },
            );
            shot.act(Action::SetPopover {
                window: shot.window.clone(),
                popover: Some(ardia_state::windows::Popover::SiteControls),
            });
            save_around(
                &mut shot,
                &format!("site-adaptive-dark-{look}"),
                &["site-controls"],
            );
        }
    }

    fn shoot_adaptive_dark_mode_in_appearance_settings() {
        for dark in [false, true] {
            let mut shot = settings_shot("en", ardia_ui::settings::rows::Pane::Appearance);
            shot.act(Action::UpdateSettings {
                patch: SettingsPatch::new()
                    .set("appearance", if dark { "dark" } else { "light" })
                    .set("adaptiveDarkMode", dark),
                from_sync: false,
            });
            shot.save(
                if dark {
                    "settings-appearance-adaptive-dark-dark"
                } else {
                    "settings-appearance-adaptive-dark-light"
                },
                0,
                560,
            );
        }
    }

    fn shoot_automatic_picture_in_picture_in_site_controls() {
        use ardia_ui::site::SitePanel;
        use ardia_ui::site::model::{AUTO_PIP, SiteBlocker, SiteSettings};
        for look in ["light", "dark"] {
            for (state, everywhere, site_off) in [
                ("on", true, false),
                ("off-for-site", true, true),
                ("off-everywhere", false, false),
            ] {
                let mut tab = None;
                let mut shot = Shot::open(|host, window| {
                    host.dispatch(Action::UpdateSettings {
                        patch: SettingsPatch::new()
                            .set("appearance", look)
                            .set("autoPictureInPicture", everywhere),
                        from_sync: false,
                    });
                    tab = host
                        .store()
                        .dispatch(Action::NewTab {
                            window: window.clone(),
                            tab: NewTab {
                                url: Some("https://www.youtube.com/watch?v=w63".into()),
                                ..NewTab::default()
                            },
                        })
                        .expect("a new tab")
                        .tab;
                });
                let tab = tab.expect("the video tab");
                shot.act(Action::UpdatePage {
                    tab: tab.clone(),
                    update: ardia_state::actions::PageUpdate {
                        title: Some("A video".into()),
                        ..Default::default()
                    },
                });
                shot.host.set_site_panel(
                    tab,
                    SitePanel {
                        video: true,
                        blocker: Some(SiteBlocker {
                            enabled: true,
                            allowed: false,
                        }),
                        settings: Some(SiteSettings::from_json(&serde_json::json!({
                            AUTO_PIP: {
                                "value": if site_off || !everywhere { "block" } else { "allow" },
                                "isDefault": !site_off
                            },
                            "sound": {"value": "allow", "isDefault": false}
                        }))),
                        ..SitePanel::default()
                    },
                );
                shot.act(Action::SetPopover {
                    window: shot.window.clone(),
                    popover: Some(ardia_state::windows::Popover::SiteControls),
                });
                save_around(
                    &mut shot,
                    &format!("site-auto-pip-{state}-{look}"),
                    &["site-controls"],
                );
                if state == "on" {
                    let row = bounds_of(&mut shot, "site-auto-pip").center();
                    press(&mut shot, row);
                    save_around(
                        &mut shot,
                        &format!("site-auto-pip-menu-{look}"),
                        &["site-controls", "context-menu"],
                    );
                }
            }
        }
    }

    fn grainy_space(host: &MockUiHost, dark: bool) {
        let mode = if dark { "dark" } else { "light" };
        host.dispatch(Action::UpdateSettings {
            patch: SettingsPatch::new()
                .set("appearance", mode)
                .set("spacesFollowAppearance", false),
            from_sync: false,
        });
        let theme: Arc<ardia_theme::ProfileTheme> = Arc::new(
            serde_json::from_value(serde_json::json!({
                "angle": 135, "grain": 1, "intensity": 1, "mode": mode, "texture": "grain", "translucency": 0,
                "stops": [
                    {"color": {"a": 1, "r": 0.48, "g": 0.25, "b": 0.86}, "x": 0.2, "y": 0.2},
                    {"color": {"a": 1, "r": 0.96, "g": 0.55, "b": 0.24}, "x": 0.8, "y": 0.8}
                ]
            }))
            .expect("a profile theme"),
        );
        let profiles: Vec<_> = host.store().snapshot().profile_order.to_vec();
        for profile in profiles {
            host.dispatch(Action::UpdateProfile {
                profile,
                patch: ardia_state::ProfilePatch {
                    theme: Some(Some(Arc::clone(&theme))),
                    ..Default::default()
                },
            });
        }
    }

    fn shoot_the_sidebar_grain_without_native_materials() {
        for dark in [false, true] {
            let mode = if dark { "dark" } else { "light" };
            let mut shot = Shot::open(|host, window| {
                grainy_space(host, dark);
                titled_tabs(host, window, 5);
            });
            shot.film_frame(&format!("docked-sidebar-grain-{mode}"), 0, 360, 460);
            let window = shot.window.clone();
            shot.act(Action::ToggleSidebar { window });
            shot.pointer(Point {
                x: Pixels::from(300.0),
                y: Pixels::from(300.0),
            });
            shot.pointer(Point {
                x: Pixels::from(1.0),
                y: Pixels::from(300.0),
            });
            shot.settle();
            shot.film_frame(&format!("peek-sidebar-grain-{mode}"), 0, 360, 460);
        }
    }

    fn tabs_awake_in_chromium(
        host: &MockUiHost,
        window: &WindowId,
        appearance: &str,
        layout: TabLayout,
    ) -> Vec<TabId> {
        host.dispatch(Action::SetTabLayout {
            window: Some(window.clone()),
            layout,
        });
        host.dispatch(Action::UpdateSettings {
            patch: SettingsPatch::new()
                .set("appearance", appearance)
                .set("fadeUnloadedTabs", true),
            from_sync: false,
        });
        let titles = ["Inbox", "Quarterly plan", "Design review", "Release notes"];
        let tabs: Vec<TabId> = titles
            .iter()
            .enumerate()
            .filter_map(|(n, title)| {
                let tab = host
                    .store()
                    .dispatch(Action::NewTab {
                        window: window.clone(),
                        tab: NewTab {
                            url: Some(format!("https://bulk-sleep{n}.example/")),
                            ..NewTab::default()
                        },
                    })
                    .expect("a new tab")
                    .tab?;
                host.dispatch(Action::UpdatePage {
                    tab: tab.clone(),
                    update: ardia_state::actions::PageUpdate {
                        title: Some((*title).into()),
                        engine_tab_id: Some(Some(format!("engine-{n}"))),
                        ..Default::default()
                    },
                });
                Some(tab)
            })
            .collect();
        host.dispatch(Action::ActivateTab {
            tab: tabs[0].clone(),
        });
        tabs
    }

    fn right_click(shot: &mut Shot, at: Point<Pixels>) {
        for input in [
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Right,
                position: at,
                modifiers: Modifiers::none(),
                click_count: 1,
                first_mouse: false,
            }),
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Right,
                position: at,
                modifiers: Modifiers::none(),
                click_count: 1,
            }),
        ] {
            mouse(shot, input);
        }
        shot.settle();
    }

    fn drawn(shot: &mut Shot, selector: &str) -> Option<gpui::Bounds<Pixels>> {
        shot.settle();
        shot.cx
            .update_window(shot.handle, |_, window, _| window.debug_bounds(selector))
            .expect("the window is open")
    }

    fn pick_and_reopen(shot: &mut Shot, name: &str, item: &str, reopen_at: Point<Pixels>) {
        let Some(bounds) = drawn(shot, item) else {
            eprintln!("{name}: {item} is not in the menu");
            return;
        };
        press(shot, bounds.center());
        shot.film_frame(&format!("{name}-slept"), 0, 300, 260);
        right_click(shot, reopen_at);
        shot.film_frame(&format!("{name}-reopened"), 0, 560, 620);
    }

    fn shoot_bulk_sleep_tab_menus() {
        for appearance in ["light", "dark"] {
            let mut tabs: Vec<TabId> = Vec::new();
            let mut shot = Shot::open(|host, window| {
                tabs = tabs_awake_in_chromium(host, window, appearance, TabLayout::Sidebar)
            });
            let background = row_centre(&mut shot, tabs[2].as_str());
            right_click(&mut shot, background);
            let name = format!("bulk-sleep-sidebar-one-{appearance}");
            shot.film_frame(&name, 0, 560, 620);
            pick_and_reopen(&mut shot, &name, "menu-sleepOthers", background);

            let mut tabs: Vec<TabId> = Vec::new();
            let mut shot = Shot::open(|host, window| {
                tabs = tabs_awake_in_chromium(host, window, appearance, TabLayout::Sidebar)
            });
            shot.act(Action::SelectTabs {
                window: shot.window.clone(),
                tabs: vec![tabs[0].clone(), tabs[2].clone()],
            });
            let selected = row_centre(&mut shot, tabs[2].as_str());
            right_click(&mut shot, selected);
            let name = format!("bulk-sleep-sidebar-selection-{appearance}");
            shot.film_frame(&name, 0, 560, 620);
            pick_and_reopen(&mut shot, &name, "menu-sleepOthers", selected);

            let mut tabs: Vec<TabId> = Vec::new();
            let mut shot = Shot::open(|host, window| {
                tabs = tabs_awake_in_chromium(host, window, appearance, TabLayout::Sidebar)
            });
            shot.act(Action::SetTabLayout {
                window: Some(shot.window.clone()),
                layout: TabLayout::Top,
            });
            shot.act(Action::SelectTabs {
                window: shot.window.clone(),
                tabs: vec![tabs[1].clone(), tabs[3].clone()],
            });
            let chip = ardia_ui::sidebar::strip_hover::with(shot.window.as_str(), |s| {
                s.anchors.get(&tabs[3]).copied()
            })
            .expect("the chip is placed")
            .center();
            right_click(&mut shot, chip);
            let name = format!("bulk-sleep-strip-selection-{appearance}");
            shot.film_frame(&name, 0, 1400, 360);
            if let Some(bounds) = drawn(&mut shot, "menu-sleep") {
                press(&mut shot, bounds.center());
                shot.film_frame(&format!("{name}-slept"), 0, 1400, 60);
            }
        }
    }

    fn shoot_the_sidebar_media_card() {
        for dark in [false, true] {
            for muted in [false, true] {
                let mode = if dark { "dark" } else { "light" };
                let state = if muted { "muted" } else { "playing" };
                let mut shot = Shot::open(|host, window| {
                    host.dispatch(Action::UpdateSettings {
                        patch: SettingsPatch::new().set("appearance", mode),
                        from_sync: false,
                    });
                    let first = host
                        .store()
                        .snapshot()
                        .active_tab(window.as_str())
                        .map(|t| t.id.clone())
                        .expect("the first tab");
                    let tab = host
                        .store()
                        .dispatch(Action::NewTab {
                            window: window.clone(),
                            tab: NewTab {
                                url: Some("https://music.example/album".into()),
                                ..NewTab::default()
                            },
                        })
                        .expect("a new tab")
                        .tab
                        .expect("its id");
                    let report =
                        ardia_ui::media::session::NowPlaying::sanitized(&serde_json::json!({
                            "title": "Northern Lights",
                            "artist": "The Quiet Hours",
                            "playbackState": "playing",
                            "position": 72.0,
                            "duration": 241.0,
                            "playbackRate": 1.0,
                            "timestamp": ardia_ui::media::mini_player::now_ms(),
                            "actions": ["play", "pause", "nexttrack", "previoustrack"],
                            "controllable": true,
                            "volume": 0.6,
                        }));
                    host.set_now_playing(&tab, report, ardia_ui::media::mini_player::now_ms());
                    if muted {
                        host.dispatch(Action::SetMuted { tab, muted: true });
                    }
                    host.dispatch(Action::ActivateTab { tab: first });
                });
                shot.settle();
                let card = bounds_of(&mut shot, "sidebar-player");
                shot.pointer(card.center());
                save_around(
                    &mut shot,
                    &format!("sidebar-media-card-{mode}-{state}"),
                    &["sidebar-player-group"],
                );
            }
        }
    }

    struct HiddenFieldLook;

    impl HiddenFieldLook {
        fn wear() -> Self {
            let doc = serde_json::json!({"layout": {"hide": ["addressField"]}});
            let mut problems = Vec::new();
            let look = ardia_theme::theme_look::parse_look(
                "hidden-field.json",
                doc.as_object().expect("an object"),
                &mut problems,
            );
            assert!(problems.is_empty(), "{problems:?}");
            ardia_theme::theme_look::set_thread_look(
                ardia_theme::theme_look::ThreadLook::from_override(look),
            );
            HiddenFieldLook
        }
    }

    impl Drop for HiddenFieldLook {
        fn drop(&mut self) {
            ardia_theme::theme_look::set_thread_look(ardia_theme::theme_look::ThreadLook::Inherit);
        }
    }

    fn shoot_a_scrolled_arc_sidebar_with_its_field_hidden() {
        for (name, minimalism) in [
            ("arc-scrolled-minimalism", true),
            ("arc-scrolled-theme-hidden-field", false),
        ] {
            let _look = (!minimalism).then(HiddenFieldLook::wear);
            let mut shot = Shot::open(|host, window| {
                titled_tabs(host, window, 40);
                let patch = if minimalism {
                    SettingsPatch::new().set("minimalismMode", true)
                } else {
                    SettingsPatch::new().set("addressBar", "sidebar")
                };
                host.dispatch(Action::UpdateSettings {
                    patch,
                    from_sync: false,
                });
            });
            shot.cx
                .update_window(shot.handle, |_, window, cx| {
                    window.dispatch_event(
                        PlatformInput::Scroll(gpui::ScrollEvent {
                            position: Point {
                                x: Pixels::from(110.0),
                                y: Pixels::from(400.0),
                            },
                            delta: gpui::ScrollDelta::Pixels(Point {
                                x: Pixels::from(0.0),
                                y: Pixels::from(-240.0),
                            }),
                            ..Default::default()
                        }),
                        cx,
                    );
                })
                .expect("the window is open");
            shot.settle();
            shot.film_frame(name, 0, 300, 200);
        }
    }

    fn window_image(
        shot: &mut Shot,
        handle: AnyWindowHandle,
        width: f32,
        height: f32,
    ) -> image::RgbaImage {
        shot.cx
            .update_window(handle, |_, window, _| window.refresh())
            .expect("the window is open");
        shot.cx.run_until_parked();
        let image = shot
            .cx
            .capture_screenshot(handle)
            .expect("an offscreen render");
        let scale = image.width() as f32
            / shot
                .cx
                .update_window(handle, |_, window, _| {
                    f32::from(window.viewport_size().width)
                })
                .expect("the window is open");
        let w = ((width * scale) as u32).min(image.width());
        let h = ((height * scale) as u32).min(image.height());
        image::imageops::crop_imm(&image, 0, 0, w, h).to_image()
    }

    fn sidebar_text_stage(appearance: &str, minimalism: bool) -> (Shot, AnyWindowHandle) {
        use ardia_ui::settings::rows::Pane;
        use ardia_ui::settings::{SettingsDestination, request};
        let mut shot = Shot::open(|host, window| {
            host.dispatch(Action::UpdateSettings {
                patch: SettingsPatch::new()
                    .set("appearance", appearance)
                    .set("minimalismMode", minimalism),
                from_sync: false,
            });
            let mut tabs = Vec::new();
            for (url, title) in [
                ("https://mail.example/", "Mail"),
                ("https://calendar.example/", "Calendar"),
                ("https://chat.example/", "Chat"),
                (
                    "https://docs.example/plan",
                    "Quarterly planning: goals, owners and dates",
                ),
                ("https://docs.example/review", "Design review notes"),
                ("https://docs.example/spec", "Sidebar spec"),
                (
                    "https://news.example/",
                    "Morning news: the week ahead in tech",
                ),
                ("https://recipes.example/", "Weeknight recipes"),
            ] {
                let tab = host
                    .store()
                    .dispatch(Action::NewTab {
                        window: window.clone(),
                        tab: NewTab {
                            url: Some(url.into()),
                            ..NewTab::default()
                        },
                    })
                    .expect("a new tab")
                    .tab
                    .expect("a tab id");
                host.dispatch(Action::UpdatePage {
                    tab: tab.clone(),
                    update: ardia_state::actions::PageUpdate {
                        title: Some(title.into()),
                        ..Default::default()
                    },
                });
                tabs.push(tab);
            }
            for tab in &tabs[..3] {
                host.dispatch(Action::SetPin {
                    tab: tab.clone(),
                    pin: Some(ardia_state::model::TabPin::TILE),
                });
            }
            host.dispatch(Action::GroupTabs {
                tabs: tabs[3..6].to_vec(),
                name: "Work".into(),
                pinned: false,
            });
            host.dispatch(Action::GroupTabs {
                tabs: tabs[4..6].to_vec(),
                name: "Design".into(),
                pinned: false,
            });
            host.dispatch(Action::ActivateTab {
                tab: tabs[4].clone(),
            });
        });
        let shared: Arc<dyn UiHost> = shot.host.clone();
        let settings = shot
            .cx
            .update(|cx| {
                request(
                    SettingsDestination {
                        reveal: Some("appearance.sidebarTextSize"),
                        ..SettingsDestination::pane(Pane::Appearance)
                    },
                    cx,
                );
                ardia_ui::open_settings_window(shared, cx)
            })
            .expect("settings open");
        shot.settle();
        (shot, settings)
    }

    fn sidebar_text_frame(shot: &mut Shot, settings: AnyWindowHandle, name: &str, n: usize) {
        shot.settle();
        let main = shot.handle;
        let browser = window_image(shot, main, 300.0, 600.0);
        let pane = window_image(shot, settings, 820.0, 600.0);
        let height = browser.height().max(pane.height());
        let mut frame = image::RgbaImage::from_pixel(
            browser.width() + pane.width(),
            height,
            image::Rgba([128, 128, 128, 255]),
        );
        image::imageops::overlay(&mut frame, &browser, 0, 0);
        image::imageops::overlay(&mut frame, &pane, i64::from(browser.width()), 0);
        let dir = PathBuf::from(
            std::env::var("ARDIA_SHOTS").unwrap_or_else(|_| "/tmp/ardia-shots".into()),
        );
        std::fs::create_dir_all(&dir).expect("the shots folder");
        let label = std::env::var("ARDIA_SHOT_LABEL").unwrap_or_else(|_| "now".into());
        let path = dir.join(format!("{name}-{label}-{n:02}.png"));
        frame.save(&path).expect("the png is written");
        eprintln!("wrote {}", path.display());
    }

    fn film_sidebar_text_sizes() {
        let walk = [
            serde_json::json!("default"),
            serde_json::json!(11),
            serde_json::json!(12),
            serde_json::json!("default"),
            serde_json::json!(14),
            serde_json::json!("large"),
            serde_json::json!(16),
            serde_json::json!("larger"),
            serde_json::json!(18),
            serde_json::json!(19),
            serde_json::json!(20),
        ];
        for appearance in ["light", "dark"] {
            let (mut shot, settings) = sidebar_text_stage(appearance, false);
            for (n, size) in walk.iter().enumerate() {
                shot.host.dispatch(Action::UpdateSettings {
                    patch: SettingsPatch::new().set("sidebarTextSize", size.clone()),
                    from_sync: false,
                });
                sidebar_text_frame(
                    &mut shot,
                    settings,
                    &format!("sidebar-text-size-{appearance}"),
                    n,
                );
            }
        }
        let (mut shot, settings) = sidebar_text_stage("light", true);
        for (n, size) in [serde_json::json!(11), serde_json::json!(20)]
            .iter()
            .enumerate()
        {
            shot.host.dispatch(Action::UpdateSettings {
                patch: SettingsPatch::new().set("sidebarTextSize", size.clone()),
                from_sync: false,
            });
            sidebar_text_frame(&mut shot, settings, "sidebar-text-size-minimalism", n);
        }
    }

    pub fn main() {
        if std::env::var_os("ARDIA_SHOTS").is_none() {
            eprintln!("shots: set ARDIA_SHOTS=<dir> and ARDIA_SHOT_LABEL=<label> to render them");
            return;
        }
        let films: &[(&str, fn())] = &[
            ("sidebar-text-size", film_sidebar_text_sizes),
            ("settings-languages", shoot_settings_in_each_language),
            (
                "browser-languages",
                shoot_the_browser_window_in_each_language,
            ),
            (
                "sidebar-grain",
                shoot_the_sidebar_grain_without_native_materials,
            ),
            ("plugin-chrome", shoot_plugin_chrome_slots_and_docks),
            (
                "plugin-sidebar-footer",
                shoot_a_plugin_in_the_sidebar_footer,
            ),
            (
                "site-auto-pip",
                shoot_automatic_picture_in_picture_in_site_controls,
            ),
            ("sleeping-tabs", shoot_sleeping_and_live_tabs_side_by_side),
            (
                "copy-url-hint",
                shoot_the_copy_url_hint_after_copying_the_address,
            ),
            ("copy-url-hint-film", film_the_copy_url_hint_arriving),
            ("tab-speakers", shoot_tab_speakers),
            (
                "share-native-picker",
                shoot_the_share_sheet_with_and_without_the_native_picker,
            ),
            (
                "settings-auto-hide",
                shoot_the_auto_hide_tabs_row_in_settings,
            ),
            (
                "settings-save-passwords",
                shoot_the_save_passwords_note_in_settings,
            ),
            (
                "settings-theme-hex",
                shoot_the_theme_editor_hex_field_in_settings,
            ),
            ("settings-plugins", shoot_the_plugins_settings),
            ("control-pill", shoot_the_control_pill),
            ("tab-containers", shoot_tab_containers),
            (
                "new-tab-insert",
                film_a_new_tab_opening_next_to_the_current_one,
            ),
            ("new-tab-end", film_a_new_tab_opening_above_the_new_tab_row),
            (
                "fold-after-new-tab",
                film_a_group_folding_right_after_a_new_tab,
            ),
            (
                "fold-holding-active",
                film_folding_a_group_holding_the_active_tab,
            ),
            (
                "unfold-holding-active",
                film_unfolding_a_group_holding_the_active_tab,
            ),
            (
                "fold-active-outside",
                film_folding_a_group_with_the_active_tab_outside,
            ),
            ("sidebar-close", film_the_sidebar_closing),
            (
                "space-switch-top-apps",
                film_a_space_switch_between_top_apps_and_none,
            ),
            ("hold-on-tab", film_holding_a_tab_on_another),
            (
                "drop-under-pinned-group",
                film_a_row_dropped_under_a_pinned_group,
            ),
            ("split-pane-reorder", film_a_split_pane_reordered),
            ("split-pane-drag-out", film_a_split_pane_dragged_out),
            ("tab-switcher-split", shoot_the_tab_switcher_over_a_split),
            ("split-top-apps", shoot_split_top_apps),
            ("pinned-folder-open", film_a_pinned_folder_opening),
            ("top-app-split", film_a_top_app_dragged_into_split_view),
            (
                "top-app-sidebar-split",
                film_a_top_app_held_on_a_sidebar_tab,
            ),
            ("nested-group", shoot_grouping_across_a_nested_group),
            (
                "selected-row-dark-green",
                shoot_the_selected_row_resting_and_lifted_in_dark_green,
            ),
            ("tab-hover-cards", shoot_the_tab_hover_cards),
            ("handoff-card", shoot_the_handoff_card),
            ("handoff-pill", shoot_the_handoff_pill),
            ("agent-mark", shoot_the_agent_mark),
            (
                "sidebar-theme-width-reset",
                shoot_the_sidebar_edge_double_clicked_under_a_theme_width,
            ),
            (
                "arc-scrolled-hidden-field",
                shoot_a_scrolled_arc_sidebar_with_its_field_hidden,
            ),
            ("sidebar-media-card", shoot_the_sidebar_media_card),
            ("bulk-sleep-menus", shoot_bulk_sleep_tab_menus),
            (
                "adaptive-dark-site-controls",
                shoot_adaptive_dark_mode_in_site_controls,
            ),
            (
                "adaptive-dark-settings",
                shoot_adaptive_dark_mode_in_appearance_settings,
            ),
            (
                "extension-popup",
                shoot_an_extension_popup_before_its_page_paints,
            ),
        ];
        if let Ok(only) = std::env::var("ARDIA_SHOT_ONLY") {
            for &(name, film) in films {
                if only.split(',').any(|o| o == name) {
                    film();
                }
            }
            return;
        }
        shoot_a_hovered_strip_tab();
        shoot_the_bookmarks_bar_on_a_light_site_in_a_dark_window();
        for &(_, film) in films {
            film();
        }
    }
}

#[cfg(target_os = "macos")]
fn main() {
    mac::main();
}

#[cfg(not(target_os = "macos"))]
fn main() {}
