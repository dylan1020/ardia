use ardia_state::settings::SettingsPatch;
use ardia_state::tabs::Tab;
use ardia_state::{Action, TabId};
use serde_json::Value;

use crate::keybindings::hint;
use crate::msg::Msg;
use crate::pages::reader;
use crate::popovers::context_menu::{MenuEntry, MenuItem};
use crate::popovers::tab_menu_extras::unread_entries;
use crate::primitives::icons::Icon;
use crate::settings::SettingsDestination;
use crate::settings::rows::Pane;
use crate::site::SiteMsg;
use crate::site::model::{self, ReloadBlocker, SiteAnswer, SiteSound};
use crate::window::chrome::Chrome;

#[derive(Clone, Debug, PartialEq)]
pub enum SiteMenu {
    Permission {
        tab: TabId,
        kind: &'static str,
    },
    AddExtension,
    Languages(TabId),
    Translate(TabId),
    Engine(TabId),
    AutoPip(TabId),
    More {
        tab: TabId,
        featured: Vec<&'static str>,
        cast: bool,
    },
}

pub fn permission_menu(c: &Chrome, tab: &Tab, kind: &'static str) -> Vec<MenuEntry> {
    let Some(permission) = model::SITE_PERMISSIONS.iter().find(|p| p.kind == kind) else {
        return Vec::new();
    };
    let data = c.host.site_panel(&tab.id);
    let sound = SiteSound {
        site_muted: ardia_state::mute::site_muted(c.state, tab),
        sound_blocked: data
            .settings
            .as_ref()
            .and_then(|s| s.get("sound"))
            .is_some_and(|s| s.value == model::SettingValue::Block),
    };
    let current = model::permission_value(
        kind,
        data.settings.as_ref(),
        sound,
        c.state.settings.block_autoplay_everywhere,
    );
    permission
        .choices
        .iter()
        .map(|value| {
            MenuItem::new(
                format!("site-choice:{kind}:{}", value.as_str()),
                model::choice_title(kind, *value),
            )
            .checked(Some(*value) == current)
            .msg(Msg::Site(SiteMsg::Answer(
                tab.id.clone(),
                SiteAnswer::SetPermission {
                    kind: kind.to_owned(),
                    value: *value,
                },
            )))
            .entry()
        })
        .collect()
}

pub fn auto_pip_menu(c: &Chrome, tab: &Tab) -> Vec<MenuEntry> {
    let data = c.host.site_panel(&tab.id);
    let state = model::SiteAutoPip::of(
        c.state.settings.auto_picture_in_picture,
        data.settings.as_ref(),
    );
    let current = state.current();
    model::AUTO_PIP_CHOICES
        .iter()
        .map(|&choice| {
            let mut item = MenuItem::new(
                format!("site-auto-pip:{}", choice.id()),
                choice.menu_title(),
            )
            .checked(choice == current);
            if let Some(everywhere) = state.everywhere_for(choice) {
                item = item.msg(Msg::Store(ardia_state::Action::UpdateSettings {
                    patch: ardia_state::settings::SettingsPatch::new()
                        .set("autoPictureInPicture", everywhere),
                    from_sync: false,
                }));
            }
            if choice == model::AutoPip::OffEverywhere {
                item = item.msg(Msg::Site(SiteMsg::Answer(
                    tab.id.clone(),
                    SiteAnswer::AutoPipOffEverywhere,
                )));
            }
            if state.blocks_here_before_turning_on(choice) {
                item = item.msg(Msg::Site(SiteMsg::Answer(
                    tab.id.clone(),
                    SiteAnswer::AutoPipOffOnlyHere,
                )));
            }
            if let Some(value) = state.site_value_for(choice) {
                item = item.msg(Msg::Site(SiteMsg::Answer(
                    tab.id.clone(),
                    SiteAnswer::SetPermission {
                        kind: model::AUTO_PIP.to_owned(),
                        value,
                    },
                )));
            }
            item = item.msg(if choice == current {
                Msg::Noop
            } else {
                Msg::Count(choice.count())
            });
            item.entry()
        })
        .collect()
}

pub fn reload_blocker(c: &Chrome, tab: &TabId) -> ReloadBlocker {
    let host = c
        .state
        .tab(tab.as_str())
        .map(|tab| ardia_state::omnibox::url::host_of(&tab.url))
        .unwrap_or_default();
    ReloadBlocker::of(c.host.content_blocker().as_ref(), &host)
}

pub fn blocking_item(tab: &TabId, blocker: ReloadBlocker) -> MenuEntry {
    let item = MenuItem::new("blocking", "Block Ads & Trackers")
        .icon(Icon::Shield)
        .checked(blocker == ReloadBlocker::On)
        .enabled(blocker != ReloadBlocker::Unavailable);
    match blocker {
        ReloadBlocker::Unavailable => item,
        ReloadBlocker::OffInSettings => item.msg(Msg::SettingsAt(Pane::General)),
        ReloadBlocker::On | ReloadBlocker::Off => item.msg(Msg::Site(SiteMsg::Answer(
            tab.clone(),
            SiteAnswer::SetBlocking(blocker == ReloadBlocker::Off),
        ))),
    }
    .entry()
}

pub fn add_extension_menu() -> Vec<MenuEntry> {
    vec![
        MenuItem::new("manage", "Manage Extensions…")
            .icon(Icon::PuzzleExtension)
            .msg(Msg::CloseOverlays)
            .msg(Msg::command("manageExtensions"))
            .entry(),
        MenuItem::new("add", "Add Extension…")
            .icon(Icon::Plus)
            .msg(Msg::CloseOverlays)
            .msg(Msg::command("addExtension"))
            .entry(),
    ]
}

pub fn site_menu(c: &Chrome, menu: &SiteMenu) -> Option<Vec<MenuEntry>> {
    match menu {
        SiteMenu::Permission { tab, kind } => {
            let tab = c.state.tab(tab.as_str())?;
            Some(permission_menu(c, tab, kind))
        }
        SiteMenu::AddExtension => Some(add_extension_menu()),
        SiteMenu::Languages(tab) => Some(languages_menu(c, tab)),
        SiteMenu::Engine(tab) => {
            let tab = c.state.tab(tab.as_str())?;
            Some(engine_menu(c, tab))
        }
        SiteMenu::Translate(tab) => {
            let tab = c.state.tab(tab.as_str())?;
            Some(translate_menu(c, tab))
        }
        SiteMenu::AutoPip(tab) => {
            let tab = c.state.tab(tab.as_str())?;
            Some(auto_pip_menu(c, tab))
        }
        SiteMenu::More {
            tab,
            featured,
            cast,
        } => {
            let tab = c.state.tab(tab.as_str())?;
            Some(more_menu(c, tab, featured, *cast))
        }
    }
}

fn zoom_entries(c: &Chrome, tab: &Tab) -> Vec<MenuEntry> {
    let default = c.state.settings.page_zoom_percent();
    let reset_title = if default == 100 {
        "Actual Size".to_owned()
    } else {
        format!("Reset Zoom to {default}%")
    };
    let zoom = |key: &'static str, title: String, symbol: &'static str, step: i32| {
        MenuItem::new(key, title).symbol(symbol).msg(Msg::Zoom {
            tab: tab.id.clone(),
            step,
        })
    };
    vec![
        zoom("zoom-in", "Zoom In".into(), "plus.magnifyingglass", 1)
            .shortcut(hint(c.state, "zoomIn"))
            .entry(),
        zoom("zoom-out", "Zoom Out".into(), "minus.magnifyingglass", -1)
            .shortcut(hint(c.state, "zoomOut"))
            .entry(),
        zoom("zoom-reset", reset_title, "1.magnifyingglass", 0)
            .shortcut(hint(c.state, "zoomReset"))
            .entry(),
    ]
}

fn reader_entries(c: &Chrome, tab: &Tab) -> Vec<MenuEntry> {
    let status = c.host.reader_status(&tab.id);
    if !status.row_shown() || !reader::has_origin(&tab.url) {
        return Vec::new();
    }
    let mut entries = vec![
        MenuItem::new("site-reader", status.toggle_title())
            .symbol("doc.plaintext")
            .msg(Msg::CloseOverlays)
            .msg(Msg::command("toggleReader"))
            .entry(),
    ];
    if status.active {
        let settings = &c.state.settings;
        let patch = |key: &str, value: Value| {
            Msg::Store(Action::UpdateSettings {
                patch: SettingsPatch::new().set(key, value),
                from_sync: false,
            })
        };
        let size = |key: &'static str, title: &'static str, symbol: &'static str, delta: i32| {
            let next = reader::stepped_reader_size(settings.reader_text_size, delta);
            let item = MenuItem::new(key, title)
                .symbol(symbol)
                .enabled(next.is_some());
            match next {
                Some(next) => item
                    .msg(Msg::Count("reader_look_changes"))
                    .msg(patch(
                        "readerTextSize",
                        serde_json::to_value(next).unwrap_or_default(),
                    ))
                    .entry(),
                None => item.entry(),
            }
        };
        entries.push(size(
            "site-reader-larger",
            "Larger Reader Text",
            "textformat.size.larger",
            1,
        ));
        entries.push(size(
            "site-reader-smaller",
            "Smaller Reader Text",
            "textformat.size.smaller",
            -1,
        ));
        entries.push(
            MenuItem::new(
                "site-reader-font",
                reader::font_switch_title(settings.reader_font),
            )
            .symbol("textformat")
            .msg(Msg::Count("reader_look_changes"))
            .msg(patch(
                "readerFont",
                serde_json::to_value(reader::other_reader_font(settings.reader_font))
                    .unwrap_or_default(),
            ))
            .entry(),
        );
    }
    entries
}

pub fn more_menu(c: &Chrome, tab: &Tab, featured: &[&'static str], cast: bool) -> Vec<MenuEntry> {
    let settings = &c.state.settings;
    let data = c.host.site_panel(&tab.id);
    let origin = model::site_origin(&tab.url);
    let engine_choice = c.host.offers_engine_choice();
    let page_engine = ardia_state::engines::tab_engine(c.state, tab.id.as_str());
    let webkit_page = engine_choice && page_engine == ardia_state::model::PageEngine::Webkit;
    let mut page = Vec::new();
    if cast {
        page.push(
            MenuItem::new("site-cast-row", "Cast…")
                .symbol("tv.and.mediabox")
                .msg(Msg::CloseOverlays)
                .msg(Msg::Cast(crate::host::CastCommand::Show(tab.id.clone())))
                .entry(),
        );
    }
    if engine_choice
        && origin.is_some()
        && ardia_state::engines::switchable_engine(settings, &tab.url)
    {
        let other = ardia_state::engines::other_engine(page_engine);
        page.push(
            MenuItem::new(
                "site-other-engine",
                format!("Open Page in {}", ardia_state::engines::engine_name(other)),
            )
            .symbol(ardia_state::engines::engine_symbol(other))
            .msg(Msg::CloseOverlays)
            .msg(Msg::Site(SiteMsg::TogglePageEngine(tab.id.clone())))
            .entry(),
        );
    }
    let Some(origin) = origin else {
        return crate::popovers::context_menu::sections(vec![zoom_entries(c, tab), page]);
    };
    if page_engine == ardia_state::model::PageEngine::Chromium && !tab.profile_id.is_incognito() {
        page.push(
            MenuItem::new("site-install-app", "Install Page as App…")
                .symbol("square.and.arrow.down.on.square")
                .msg(Msg::CloseOverlays)
                .msg(Msg::Command(format!("installPageAsApp:{}", tab.id).into()))
                .entry(),
        );
    }
    let mut content = reader_entries(c, tab);
    if data.translate.available
        && (data.translate.source.is_some() || data.translate.translated || data.translate.never)
    {
        content.push(
            MenuEntry::submenu("site-translate", "Translate", None, translate_menu(c, tab))
                .symbol("translate"),
        );
    }
    let others: Vec<MenuEntry> = model::site_permissions_for(webkit_page)
        .filter(|permission| !featured.contains(&permission.kind))
        .map(|permission| {
            MenuEntry::submenu(
                format!("site-other:{}", permission.kind),
                permission.title,
                None,
                permission_menu(c, tab, permission.kind),
            )
            .symbol(permission.icon)
        })
        .collect();
    let mut settings_group = Vec::new();
    if !others.is_empty() {
        settings_group.push(
            MenuEntry::submenu("site-permissions", "Permissions", None, others)
                .symbol("hand.raised"),
        );
    }
    if page_engine == ardia_state::model::PageEngine::Chromium {
        settings_group.push(
            MenuItem::new("site-settings", "Site Settings…")
                .symbol("slider.horizontal.3")
                .msg(Msg::CloseOverlays)
                .msg(Msg::Count("site_settings_opens_from_site_controls"))
                .msg(Msg::SettingsTo(SettingsDestination::site(
                    tab.profile_id.clone(),
                    origin,
                )))
                .entry(),
        );
    }
    let mut clear: Vec<MenuEntry> = data
        .cleared
        .map(|note| MenuEntry::Header(note.into()))
        .into_iter()
        .collect();
    clear.push(
        MenuItem::new("site-clear", "Clear Cookies and Site Data…")
            .symbol("trash")
            .msg(Msg::Site(SiteMsg::Answer(
                tab.id.clone(),
                SiteAnswer::ClearData,
            )))
            .entry(),
    );
    clear.extend(unread_entries(c.state, tab, true));
    crate::popovers::context_menu::sections(vec![
        zoom_entries(c, tab),
        page,
        content,
        settings_group,
        clear,
    ])
}

fn language_items(tab: &TabId, languages: Vec<model::TranslateLanguage>) -> Vec<MenuEntry> {
    languages
        .into_iter()
        .map(|language| {
            MenuItem::new(format!("translate-language:{}", language.id), language.name)
                .checked(language.current)
                .msg(Msg::Site(SiteMsg::Answer(
                    tab.clone(),
                    SiteAnswer::TranslateTo(language.id),
                )))
                .entry()
        })
        .collect()
}

pub fn languages_menu(c: &Chrome, tab: &TabId) -> Vec<MenuEntry> {
    language_items(tab, c.host.translate_languages(tab))
}

pub fn translate_menu(c: &Chrome, tab: &Tab) -> Vec<MenuEntry> {
    translate_menu_entries(
        &tab.id,
        &c.host.translate_view(&tab.id),
        c.host.translate_languages(&tab.id),
        tab.profile_id.is_incognito(),
    )
}

pub fn translate_menu_entries(
    tab: &TabId,
    view: &model::TranslateView,
    languages: Vec<model::TranslateLanguage>,
    incognito: bool,
) -> Vec<MenuEntry> {
    let answer = |answer: SiteAnswer| Msg::Site(SiteMsg::Answer(tab.clone(), answer));
    let first = if view.translated {
        MenuItem::new("original", "Show Original")
            .icon(Icon::Undo)
            .msg(answer(SiteAnswer::ShowOriginal))
            .entry()
    } else {
        MenuItem::new("translate", format!("Translate to {}", view.target_name))
            .icon(Icon::Globe)
            .msg(answer(SiteAnswer::Translate))
            .entry()
    };
    let languages = language_items(tab, languages);
    let mut lead = vec![first];
    if !languages.is_empty() {
        lead.push(MenuEntry::submenu(
            "choose",
            "Choose Another Language",
            Some(Icon::Globe),
            languages,
        ));
    }
    let never = (!incognito).then(|| {
        MenuItem::new("never", "Never Translate This Site")
            .checked(view.never)
            .msg(answer(SiteAnswer::NeverTranslate(!view.never)))
            .entry()
    });
    crate::popovers::context_menu::sections(vec![lead, never.into_iter().collect()])
}

pub struct EngineChoice {
    pub page_engine: ardia_state::model::PageEngine,
    pub rule: Option<ardia_state::model::PageEngine>,
    pub recommended: ardia_state::model::PageEngine,
    pub streaming: bool,
    pub private: bool,
}

impl EngineChoice {
    pub fn of(state: &ardia_state::BrowserState, tab: &Tab) -> Self {
        use ardia_state::engines;
        let settings = &state.settings;
        EngineChoice {
            page_engine: engines::tab_engine(state, tab.id.as_str()),
            rule: engines::rule_for(settings, &tab.url),
            recommended: engines::recommended_engine_for(settings, &tab.url),
            streaming: engines::built_in_engine(settings, &tab.url).is_some(),
            private: tab.profile_id.is_incognito(),
        }
    }

    pub fn recommended_title(&self) -> String {
        let name = ardia_state::engines::engine_name(self.recommended);
        if self.streaming {
            format!("Recommended ({name})")
        } else {
            format!("Default ({name})")
        }
    }

    pub fn opens_in(&self) -> String {
        use ardia_state::engines::engine_name;
        if self.private {
            engine_name(self.page_engine).to_owned()
        } else if let Some(rule) = self.rule {
            engine_name(rule).to_owned()
        } else {
            self.recommended_title()
        }
    }

    pub fn checked(&self, engine: ardia_state::model::PageEngine) -> bool {
        if self.private {
            self.page_engine == engine
        } else {
            self.rule == Some(engine)
        }
    }
}

pub fn engine_menu(c: &Chrome, tab: &Tab) -> Vec<MenuEntry> {
    use ardia_state::model::PageEngine;
    let choice = EngineChoice::of(c.state, tab);
    let mut entries = Vec::new();
    if !choice.private {
        entries.push(
            MenuItem::new("site-engine:default", choice.recommended_title())
                .checked(choice.rule.is_none())
                .msg(Msg::CloseOverlays)
                .msg(Msg::Site(SiteMsg::OpenIn(tab.id.clone(), None)))
                .entry(),
        );
        entries.push(MenuEntry::Separator);
    }
    for (id, engine) in [
        ("site-engine:chromium", PageEngine::Chromium),
        ("site-engine:webkit", PageEngine::Webkit),
    ] {
        entries.push(
            MenuItem::new(id, ardia_state::engines::engine_name(engine))
                .checked(choice.checked(engine))
                .msg(Msg::CloseOverlays)
                .msg(Msg::Site(SiteMsg::OpenIn(tab.id.clone(), Some(engine))))
                .entry(),
        );
    }
    entries
}

pub fn engine_titles(state: &ardia_state::BrowserState, tab: &Tab) -> Vec<(String, bool)> {
    use ardia_state::model::PageEngine;
    let choice = EngineChoice::of(state, tab);
    let mut titles = Vec::new();
    if !choice.private {
        titles.push((choice.recommended_title(), choice.rule.is_none()));
    }
    for engine in [PageEngine::Chromium, PageEngine::Webkit] {
        titles.push((
            ardia_state::engines::engine_name(engine).to_owned(),
            choice.checked(engine),
        ));
    }
    titles
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::popovers::context_menu::titles;

    #[test]
    fn translate_menu_matches_the_old_button_menu() {
        let tab = TabId::new("t");
        let view = model::TranslateView {
            available: true,
            target_name: "English".into(),
            ..model::TranslateView::default()
        };
        let languages = vec![model::TranslateLanguage {
            id: "de".into(),
            name: "German".into(),
            current: false,
        }];
        let entries = translate_menu_entries(&tab, &view, languages.clone(), false);
        assert_eq!(
            titles(&entries),
            vec![
                "Translate to English",
                "Choose Another Language",
                "-",
                "Never Translate This Site"
            ]
        );
        let translated = model::TranslateView {
            translated: true,
            ..view
        };
        let entries = translate_menu_entries(&tab, &translated, Vec::new(), true);
        assert_eq!(titles(&entries), vec!["Show Original"]);
        let MenuEntry::Item(item) = &language_items(&tab, languages)[0] else {
            panic!("a language row");
        };
        assert_eq!(
            item.msgs,
            vec![Msg::Site(SiteMsg::Answer(
                tab,
                SiteAnswer::TranslateTo("de".into())
            ))]
        );
    }
}
