//! Keyboard shortcut definitions, platform-aware formatting, dispatch, and
//! the Keyboard Shortcuts modal (`Cmd+/` / `Ctrl+/`).

use crate::app::{RustCord, Screen};
use crate::style::{icon, icon_font, medium, overlay};
use eframe::egui::{
    self, vec2, Align, Align2, Color32, CursorIcon, FontId, Frame, Key, Layout, Margin,
    Modifiers, Order, RichText, ScrollArea, Sense, Stroke, ViewportCommand,
};

/// A token in a displayed shortcut sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyToken {
    /// Command (`⌘`) on macOS, Control (`Ctrl`) elsewhere.
    Cmd,
    Shift,
    Enter,
    Esc,
    Tab,
    Literal(&'static str),
}

pub struct ShortcutEntry {
    pub label: &'static str,
    pub keys: &'static [KeyToken],
    pub macos_only: bool,
}

impl ShortcutEntry {
    pub const fn is_visible(&self, macos: bool) -> bool {
        !self.macos_only || macos
    }
}

pub struct ShortcutGroup {
    pub name: &'static str,
    pub entries: &'static [ShortcutEntry],
}

const fn entry(label: &'static str, keys: &'static [KeyToken]) -> ShortcutEntry {
    ShortcutEntry { label, keys, macos_only: false }
}

const fn macos_entry(label: &'static str, keys: &'static [KeyToken]) -> ShortcutEntry {
    ShortcutEntry { label, keys, macos_only: true }
}

/// RustCord's built-in shortcuts, shared between User Settings → System and
/// the Keyboard Shortcuts modal.
pub const SHORTCUT_GROUPS: &[ShortcutGroup] = &[
    ShortcutGroup {
        name: "Navigation",
        entries: &[
            entry("Open Quick Switcher", &[KeyToken::Cmd, KeyToken::Literal("K")]),
            entry("Search in channel, friends or settings", &[KeyToken::Cmd, KeyToken::Literal("F")]),
            entry("Navigate back", &[KeyToken::Cmd, KeyToken::Literal("[")]),
            entry("Navigate forward", &[KeyToken::Cmd, KeyToken::Literal("]")]),
        ],
    },
    ShortcutGroup {
        name: "Chat",
        entries: &[
            entry("Send message", &[KeyToken::Enter]),
            entry("New line", &[KeyToken::Shift, KeyToken::Enter]),
            entry("Mark channel as read / cancel a reply", &[KeyToken::Esc]),
            entry("Edit last message (empty box)", &[KeyToken::Literal("↑")]),
            entry("Pick from a mention, emoji or command list", &[KeyToken::Tab]),
            entry("Move in a mention, emoji or command list", &[KeyToken::Literal("↑"), KeyToken::Literal("↓")]),
        ],
    },
    ShortcutGroup {
        name: "Messages",
        entries: &[
            entry("Save an edit", &[KeyToken::Enter]),
            entry("Cancel an edit", &[KeyToken::Esc]),
            entry("Select messages (MessageSelect plugin)", &[KeyToken::Cmd, KeyToken::Shift, KeyToken::Literal("CLICK")]),
            entry("Copy the selected messages", &[KeyToken::Cmd, KeyToken::Literal("C")]),
        ],
    },
    ShortcutGroup {
        name: "Voice & Video",
        entries: &[
            entry("Toggle Mute", &[KeyToken::Cmd, KeyToken::Shift, KeyToken::Literal("M")]),
            entry("Toggle Deafen", &[KeyToken::Cmd, KeyToken::Shift, KeyToken::Literal("D")]),
        ],
    },
    ShortcutGroup {
        name: "Window & App",
        entries: &[
            entry("Open User Settings", &[KeyToken::Cmd, KeyToken::Literal(",")]),
            entry("Keyboard Shortcuts", &[KeyToken::Cmd, KeyToken::Literal("/")]),
            entry("Zoom in", &[KeyToken::Cmd, KeyToken::Literal("+")]),
            entry("Zoom out", &[KeyToken::Cmd, KeyToken::Literal("-")]),
            entry("Reset zoom", &[KeyToken::Cmd, KeyToken::Literal("0")]),
            entry("Reload RustCord", &[KeyToken::Cmd, KeyToken::Literal("R")]),
            entry("Close a window or menu", &[KeyToken::Esc]),
            macos_entry("Close window", &[KeyToken::Cmd, KeyToken::Literal("W")]),
        ],
    },
];

/// Text drawn inside a keycap badge.
pub fn keycap_label(token: KeyToken, macos: bool) -> &'static str {
    match token {
        KeyToken::Cmd => if macos { "⌘" } else { "CTRL" },
        KeyToken::Shift => if macos { "⇧" } else { "SHIFT" },
        KeyToken::Enter => if macos { "RETURN" } else { "ENTER" },
        KeyToken::Esc => "ESC",
        KeyToken::Tab => "TAB",
        KeyToken::Literal(s) => s,
    }
}

/// Compact inline shortcut string for tooltips and hints (e.g. `⌘K` vs `Ctrl+K`).
pub fn shortcut_hint_for(tokens: &[KeyToken], macos: bool) -> String {
    let part = |token: KeyToken| -> &'static str {
        match token {
            KeyToken::Cmd => if macos { "⌘" } else { "Ctrl" },
            KeyToken::Shift => if macos { "⇧" } else { "Shift" },
            KeyToken::Enter => if macos { "Return" } else { "Enter" },
            KeyToken::Esc => "Esc",
            KeyToken::Tab => "Tab",
            KeyToken::Literal(s) => s,
        }
    };
    let sep = if macos { "" } else { "+" };
    let mut out = String::new();
    for (i, &tok) in tokens.iter().enumerate() {
        if i > 0 {
            out.push_str(sep);
        }
        out.push_str(part(tok));
    }
    out
}

/// Platform-aware compact shortcut hint for the current OS.
pub fn shortcut_hint(tokens: &[KeyToken]) -> String {
    shortcut_hint_for(tokens, cfg!(target_os = "macos"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShortcutAction {
    Reload,
    ToggleSwitcher,
    ToggleSettings,
    ToggleShortcuts,
    FocusSearch,
    NavigateBack,
    NavigateForward,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleMute,
    ToggleDeafen,
    CloseWindow,
}

impl ShortcutAction {
    const fn requires_main(self) -> bool {
        !matches!(self, Self::ZoomIn | Self::ZoomOut | Self::ZoomReset | Self::CloseWindow)
    }

    const fn allows_repeat(self) -> bool {
        matches!(self, Self::ZoomIn | Self::ZoomOut)
    }
}

/// Match an app-level key press. Requires `modifiers.command && !modifiers.alt` so
/// macOS uses `Cmd`, Windows/Linux use `Ctrl`, AltGr never misfires, and macOS
/// `Ctrl+...` Emacs text-editing keys in `TextEdit` stay untouched.
pub(crate) fn match_shortcut(key: Key, modifiers: Modifiers, macos: bool) -> Option<ShortcutAction> {
    if !modifiers.command || modifiers.alt {
        return None;
    }
    match key {
        Key::R => Some(ShortcutAction::Reload),
        Key::K if !modifiers.shift => Some(ShortcutAction::ToggleSwitcher),
        Key::Comma if !modifiers.shift => Some(ShortcutAction::ToggleSettings),
        Key::Slash | Key::Questionmark => Some(ShortcutAction::ToggleShortcuts),
        Key::F if !modifiers.shift => Some(ShortcutAction::FocusSearch),
        Key::OpenBracket if !modifiers.shift => Some(ShortcutAction::NavigateBack),
        Key::CloseBracket if !modifiers.shift => Some(ShortcutAction::NavigateForward),
        Key::Plus | Key::Equals => Some(ShortcutAction::ZoomIn),
        Key::Minus => Some(ShortcutAction::ZoomOut),
        Key::Num0 => Some(ShortcutAction::ZoomReset),
        Key::M if modifiers.shift => Some(ShortcutAction::ToggleMute),
        Key::D if modifiers.shift => Some(ShortcutAction::ToggleDeafen),
        Key::W if macos && !modifiers.shift => Some(ShortcutAction::CloseWindow),
        _ => None,
    }
}

/// Step UI zoom clamped to the Settings → Appearance slider range (`50%..=200%`).
pub fn zoom_step(current: f32, delta: f32) -> f32 {
    (((current + delta) * 10.0).round() / 10.0).clamp(0.5, 2.0)
}

fn strong(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name(crate::style::BOLD.into()))
}

impl RustCord {
    /// Whether a full-screen or blocking modal is currently covering the main UI.
    fn modal_blocking_shortcuts(&self) -> bool {
        self.settings_open
            || self.server_settings_is_open()
            || self.captcha.is_some()
            || self.viewer.is_some()
            || self.full_profile.is_some()
            || self.quest_video.is_some()
            || self.add_server.is_some()
            || self.invite.is_some()
            || self.leaving.is_some()
            || self.update_confirm
            || self.manage_accounts.is_some()
            || self.stranger_confirm.is_some()
            || self.friend_nickname.is_some()
            || self.group_invite.is_some()
            || self.bot_modal.is_some()
            || self.forward.is_some()
            || self.reactions_dialog.is_some()
            || self.custom_status_dialog.is_some()
            || self.badges_view.is_some()
            || self.badge_window.is_some()
            || self.pin_confirm.is_some()
            || self.guild_dialog.is_some()
            || self.server_dialog.is_some()
            || self.remove_friend.is_some()
            || self.share_picker.is_some()
    }

    fn focus_search(&self, ctx: &egui::Context) {
        if self.settings_open {
            if !super::connections::dialog_open(ctx) {
                ctx.memory_mut(|m| m.request_focus(egui::Id::new("settings_search_edit")));
            }
            return;
        }
        if self.modal_blocking_shortcuts() || self.shortcuts_open || self.switcher.is_some() {
            return;
        }
        let in_home_page = self.current_guild.is_none() && (self.friends_open || self.current_channel.is_none());
        if in_home_page {
            if !self.requests_open && self.store_page.is_none() && self.friends_tab != crate::features::FriendsTab::AddFriend {
                ctx.memory_mut(|m| m.request_focus(egui::Id::new("friends_search_edit")));
            }
        } else if self.current_channel.is_some() && !self.guild_page_active() && !self.showing_call_view() {
            ctx.memory_mut(|m| m.request_focus(egui::Id::new("chat_search_input")));
        }
    }

    /// Handle global application shortcuts before any UI widget sees the frame's keys.
    pub fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.shortcuts_open && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.shortcuts_open = false;
        }
        let macos = cfg!(target_os = "macos");
        let allow_main = self.screen == Screen::Main && self.captcha.is_none();
        let mut actions = Vec::new();
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                let egui::Event::Key { key, pressed: true, repeat, modifiers, .. } = e else {
                    return true;
                };
                let Some(act) = match_shortcut(*key, *modifiers, macos) else {
                    return true;
                };
                if act.requires_main() && !allow_main {
                    return true;
                }
                if !*repeat || act.allows_repeat() {
                    actions.push(act);
                }
                false
            });
        });
        for act in actions {
            match act {
                ShortcutAction::Reload => self.refresh(ctx),
                ShortcutAction::ToggleSwitcher => {
                    if self.switcher.is_some() {
                        self.switcher = None;
                    } else if !self.modal_blocking_shortcuts() {
                        self.shortcuts_open = false;
                        ctx.data_mut(|d| d.insert_temp(egui::Id::new("switcher_opened"), ctx.cumulative_pass_nr()));
                        self.switcher = Some(String::new());
                    }
                }
                ShortcutAction::ToggleSettings => {
                    if self.settings_open {
                        self.close_settings(ctx);
                    } else if !self.modal_blocking_shortcuts() {
                        self.shortcuts_open = false;
                        self.switcher = None;
                        self.settings_open = true;
                    }
                }
                ShortcutAction::ToggleShortcuts => {
                    self.shortcuts_open = !self.shortcuts_open;
                    if self.shortcuts_open {
                        self.switcher = None;
                    }
                }
                ShortcutAction::FocusSearch => self.focus_search(ctx),
                ShortcutAction::NavigateBack => {
                    if !self.modal_blocking_shortcuts() && !self.shortcuts_open && self.switcher.is_none() {
                        self.navigate_history(false);
                    }
                }
                ShortcutAction::NavigateForward => {
                    if !self.modal_blocking_shortcuts() && !self.shortcuts_open && self.switcher.is_none() {
                        self.navigate_history(true);
                    }
                }
                ShortcutAction::ZoomIn | ShortcutAction::ZoomOut | ShortcutAction::ZoomReset => {
                    let target = match act {
                        ShortcutAction::ZoomIn => zoom_step(self.prefs.zoom, 0.1),
                        ShortcutAction::ZoomOut => zoom_step(self.prefs.zoom, -0.1),
                        _ => 1.0,
                    };
                    if (target - self.prefs.zoom).abs() > 0.001 {
                        self.prefs.zoom = target;
                        self.save_prefs();
                    }
                }
                ShortcutAction::ToggleMute => self.toggle_self_mute(),
                ShortcutAction::ToggleDeafen => self.toggle_self_deaf(),
                ShortcutAction::CloseWindow => ctx.send_viewport_cmd(ViewportCommand::Close),
            }
        }
    }

    /// Keyboard Shortcuts modal (`Cmd+/` / `Ctrl+/`).
    pub fn shortcuts_modal_ui(&mut self, ctx: &egui::Context) {
        if !self.shortcuts_open {
            return;
        }
        let t = self.theme.clone();
        let screen = ctx.screen_rect();
        let macos = cfg!(target_os = "macos");
        let mut close = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));

        let dim = egui::Area::new(egui::Id::new("shortcuts_modal_dim"))
            .order(Order::Tooltip)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(170));
            });

        let w = 560.0_f32.min((screen.width() - 32.0).max(280.0));
        let max_body_h = (screen.height() - 170.0).max(200.0);
        let hint = shortcut_hint(&[KeyToken::Cmd, KeyToken::Literal("/")]);
        let area = egui::Area::new(egui::Id::new("shortcuts_modal"))
            .order(Order::Tooltip)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                let frame = Frame::none()
                    .fill(t.bg_primary)
                    .rounding(12.0)
                    .stroke(Stroke::new(1.0_f32, t.border_subtle))
                    .shadow(egui::epaint::Shadow {
                        offset: vec2(0.0, 8.0),
                        blur: 24.0,
                        spread: 0.0,
                        color: Color32::from_black_alpha(140),
                    })
                    .show(ui, |ui| {
                        ui.set_width(w);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        Frame::none().inner_margin(Margin::symmetric(20.0, 16.0)).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new("Keyboard Shortcuts").font(strong(20.0)).color(t.header_primary));
                                    ui.add_space(2.0);
                                    ui.label(RichText::new(format!("Toggle anytime with {hint}")).font(medium(12.0)).color(t.text_muted));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let (xr, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Close (Esc)");
                                    if resp.hovered() {
                                        ui.painter().rect_filled(xr, 8.0, overlay(0.08));
                                    }
                                    ui.painter().text(
                                        xr.center(),
                                        Align2::CENTER_CENTER,
                                        icon::CLOSE,
                                        icon_font(14.0),
                                        if resp.hovered() { t.header_primary } else { t.interactive_normal },
                                    );
                                    close |= resp.clicked();
                                });
                            });
                        });
                        let y = ui.cursor().top();
                        ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0_f32, t.border_subtle));
                        ScrollArea::vertical()
                            .id_salt("shortcuts_modal_scroll")
                            .max_height(max_body_h)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                Frame::none().inner_margin(Margin::symmetric(20.0, 14.0)).show(ui, |ui| {
                                    for (gi, group) in SHORTCUT_GROUPS.iter().enumerate() {
                                        let visible: Vec<&ShortcutEntry> = group.entries.iter().filter(|e| e.is_visible(macos)).collect();
                                        if visible.is_empty() {
                                            continue;
                                        }
                                        if gi > 0 {
                                            ui.add_space(10.0);
                                            let y = ui.cursor().top();
                                            ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0_f32, t.border_subtle));
                                            ui.add_space(12.0);
                                        }
                                        ui.label(RichText::new(group.name.to_uppercase()).font(strong(12.0)).color(t.header_secondary));
                                        ui.add_space(6.0);
                                        for entry in visible {
                                            ui.horizontal(|ui| {
                                                ui.set_height(32.0);
                                                ui.label(RichText::new(entry.label).size(14.0).color(t.text_normal));
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    ui.spacing_mut().item_spacing.x = 4.0;
                                                    for k in entry.keys.iter().rev() {
                                                        super::settings::keycap(ui, &t, keycap_label(*k, macos));
                                                    }
                                                });
                                            });
                                        }
                                    }
                                });
                            });
                    });
                frame.response.rect
            });
        ctx.set_sublayer(dim.response.layer_id, area.response.layer_id);

        if close || super::pressed_outside(ctx, area.inner) {
            self.shortcuts_open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keycap_labels_follow_platform_conventions() {
        assert_eq!(keycap_label(KeyToken::Cmd, true), "⌘");
        assert_eq!(keycap_label(KeyToken::Shift, true), "⇧");
        assert_eq!(keycap_label(KeyToken::Enter, true), "RETURN");
        assert_eq!(keycap_label(KeyToken::Cmd, false), "CTRL");
        assert_eq!(keycap_label(KeyToken::Shift, false), "SHIFT");
        assert_eq!(keycap_label(KeyToken::Enter, false), "ENTER");
        assert_eq!(keycap_label(KeyToken::Esc, true), "ESC");
        assert_eq!(keycap_label(KeyToken::Tab, false), "TAB");
        assert_eq!(keycap_label(KeyToken::Literal("K"), true), "K");
    }

    #[test]
    fn shortcut_hints_format_macos_and_windows_labels() {
        let switcher = [KeyToken::Cmd, KeyToken::Literal("K")];
        assert_eq!(shortcut_hint_for(&switcher, true), "⌘K");
        assert_eq!(shortcut_hint_for(&switcher, false), "Ctrl+K");

        let settings = [KeyToken::Cmd, KeyToken::Literal(",")];
        assert_eq!(shortcut_hint_for(&settings, true), "⌘,");
        assert_eq!(shortcut_hint_for(&settings, false), "Ctrl+,");

        let help = [KeyToken::Cmd, KeyToken::Literal("/")];
        assert_eq!(shortcut_hint_for(&help, true), "⌘/");
        assert_eq!(shortcut_hint_for(&help, false), "Ctrl+/");

        let mute = [KeyToken::Cmd, KeyToken::Shift, KeyToken::Literal("M")];
        assert_eq!(shortcut_hint_for(&mute, true), "⌘⇧M");
        assert_eq!(shortcut_hint_for(&mute, false), "Ctrl+Shift+M");
    }

    #[test]
    fn command_shortcuts_match_and_preserve_text_editing_and_altgr() {
        let cmd_mac = Modifiers { command: true, mac_cmd: true, ..Default::default() };
        let cmd_win = Modifiers { command: true, ctrl: true, ..Default::default() };
        let ctrl_only_mac = Modifiers { ctrl: true, ..Default::default() };
        let altgr = Modifiers { command: true, ctrl: true, alt: true, ..Default::default() };

        // Core app shortcuts use `modifiers.command` on both macOS and Windows/Linux.
        for (mods, mac) in [(cmd_mac, true), (cmd_win, false)] {
            assert_eq!(match_shortcut(Key::K, mods, mac), Some(ShortcutAction::ToggleSwitcher));
            assert_eq!(match_shortcut(Key::Comma, mods, mac), Some(ShortcutAction::ToggleSettings));
            assert_eq!(match_shortcut(Key::Slash, mods, mac), Some(ShortcutAction::ToggleShortcuts));
            assert_eq!(match_shortcut(Key::Questionmark, mods, mac), Some(ShortcutAction::ToggleShortcuts));
            assert_eq!(match_shortcut(Key::F, mods, mac), Some(ShortcutAction::FocusSearch));
            assert_eq!(match_shortcut(Key::R, mods, mac), Some(ShortcutAction::Reload));
            assert_eq!(match_shortcut(Key::OpenBracket, mods, mac), Some(ShortcutAction::NavigateBack));
            assert_eq!(match_shortcut(Key::CloseBracket, mods, mac), Some(ShortcutAction::NavigateForward));
            assert_eq!(match_shortcut(Key::Plus, mods, mac), Some(ShortcutAction::ZoomIn));
            assert_eq!(match_shortcut(Key::Equals, mods, mac), Some(ShortcutAction::ZoomIn));
            assert_eq!(match_shortcut(Key::Minus, mods, mac), Some(ShortcutAction::ZoomOut));
            assert_eq!(match_shortcut(Key::Num0, mods, mac), Some(ShortcutAction::ZoomReset));

            let shifted = Modifiers { shift: true, ..mods };
            assert_eq!(match_shortcut(Key::M, shifted, mac), Some(ShortcutAction::ToggleMute));
            assert_eq!(match_shortcut(Key::D, shifted, mac), Some(ShortcutAction::ToggleDeafen));
            // Cmd+M (macOS Minimize) without Shift must not mute.
            assert_eq!(match_shortcut(Key::M, mods, mac), None);
        }

        // Cmd+W closes window on macOS only, leaving Windows/Linux Ctrl+W untouched.
        assert_eq!(match_shortcut(Key::W, cmd_mac, true), Some(ShortcutAction::CloseWindow));
        assert_eq!(match_shortcut(Key::W, cmd_win, false), None);

        // macOS physical Ctrl+key (Emacs editing in TextEdit) must not trigger Cmd shortcuts.
        assert_eq!(match_shortcut(Key::K, ctrl_only_mac, true), None);
        assert_eq!(match_shortcut(Key::F, ctrl_only_mac, true), None);
        assert_eq!(match_shortcut(Key::R, ctrl_only_mac, true), None);

        // AltGr (Ctrl+Alt) must never trigger app shortcuts.
        assert_eq!(match_shortcut(Key::R, altgr, false), None);
        assert_eq!(match_shortcut(Key::K, altgr, false), None);
        assert_eq!(match_shortcut(Key::Slash, altgr, false), None);

        // Built-in TextEdit Copy/Paste/Cut/Select All/Undo must never be intercepted.
        for k in [Key::A, Key::C, Key::V, Key::X, Key::Z] {
            assert_eq!(match_shortcut(k, cmd_mac, true), None);
            assert_eq!(match_shortcut(k, cmd_win, false), None);
        }
    }

    #[test]
    fn zoom_step_rounds_and_clamps_to_settings_range() {
        assert_eq!(zoom_step(1.0, 0.1), 1.1);
        assert_eq!(zoom_step(1.0, -0.1), 0.9);
        assert_eq!(zoom_step(2.0, 0.1), 2.0);
        assert_eq!(zoom_step(0.5, -0.1), 0.5);
    }
}
