//! 属性: what the selection is, and its rwx permissions as WinSCP edits
//! them: a 3×3 grid and an octal field that stay in step. With several items,
//! a bit that differs between them is left alone unless the user changes it.
//! On the remote side the owner and group change too, by name or number
//! (issue #198): SFTP sets numbers, so a name is known only when this
//! folder's listing shows it with its number, as in WinSCP. A change of
//! owner through subfolders is confirmed first.

use super::explorer_panel::ExplorerSender;
use super::{ExplorerPanel, FileEntry, PaneOperation, format_changed, format_size};
use crate::app::ExplorerCommand;
use crate::i18n::{t, tn};
use crate::sftp::{OwnerEdit, PermissionEdit};
use crate::shared::{commit_footer, form_error_notification};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariant, ButtonVariants as _},
    checkbox::Checkbox,
    dialog::DialogButtonProps,
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu as _, PopupMenuItem},
    separator::Separator,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// The nine rwx bits, owner read first.
const BITS: [u32; 9] = [
    0o400, 0o200, 0o100, 0o040, 0o020, 0o010, 0o004, 0o002, 0o001,
];

/// The permission grid's state for one or more items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PermissionDraft {
    value: u32,
    /// Bits that differ between the items.
    mixed: u32,
    /// Bits the user has set, by checkbox or octal field.
    touched: u32,
}

impl PermissionDraft {
    pub fn from_modes(modes: &[u32]) -> Self {
        let all = modes.iter().fold(0o777, |bits, mode| bits & mode) & 0o777;
        let any = modes.iter().fold(0, |bits, mode| bits | mode) & 0o777;
        Self {
            value: all,
            mixed: any & !all,
            touched: 0,
        }
    }

    pub fn is_checked(&self, bit: u32) -> bool {
        self.value & bit != 0
    }

    /// Differs between the items and has not been set by the user.
    #[cfg(test)]
    pub fn is_mixed(&self, bit: u32) -> bool {
        self.mixed & !self.touched & bit != 0
    }

    pub fn has_mixed(&self) -> bool {
        self.mixed & !self.touched != 0
    }

    pub fn set_bit(&mut self, bit: u32, on: bool) {
        self.touched |= bit;
        if on {
            self.value |= bit;
        } else {
            self.value &= !bit;
        }
    }

    /// A complete octal value replaces all nine bits.
    pub fn set_octal(&mut self, mode: u32) {
        self.value = mode & 0o777;
        self.touched = 0o777;
    }

    /// The octal field's text; empty while any bit is mixed.
    pub fn octal(&self) -> String {
        if self.has_mixed() {
            String::new()
        } else {
            format!("{:03o}", self.value)
        }
    }

    /// The change to apply: only the bits the user touched.
    pub fn edit(&self) -> PermissionEdit {
        PermissionEdit::new(self.value & self.touched, !self.value & self.touched)
    }
}

/// Parse three octal digits.
fn parse_octal(text: &str) -> Option<u32> {
    (text.len() == 3)
        .then(|| u32::from_str_radix(text, 8).ok())
        .flatten()
}

/// The id a field asks for: `Ok(None)` when it is empty or left alone,
/// `Err` with the text when it is neither a name `known` holds nor a
/// number. Once `touched`, the text shown at first counts too: root asked
/// for again reaches the files inside that are not root's yet.
fn requested_id(
    text: &str,
    initial: &str,
    touched: bool,
    known: &[(SharedString, u32)],
) -> Result<Option<u32>, String> {
    if text.is_empty() || (!touched && text == initial) {
        return Ok(None);
    }
    if let Some((_, id)) = known.iter().find(|(name, _)| name.as_ref() == text) {
        return Ok(Some(*id));
    }
    text.parse().map(Some).map_err(|_| text.to_string())
}

/// The owner and group names `entries` show with their numbers, one per
/// name, by name.
fn known_ids(entries: &[FileEntry]) -> [Vec<(SharedString, u32)>; 2] {
    let mut owners = BTreeMap::new();
    let mut groups = BTreeMap::new();
    for entry in entries {
        let Some((uid, gid)) = entry.ids else {
            continue;
        };
        if let Some(owner) = &entry.owner {
            owners.entry(owner.to_string()).or_insert(uid);
        }
        if let Some(group) = &entry.group {
            groups.entry(group.to_string()).or_insert(gid);
        }
    }
    [owners, groups].map(|names| {
        names
            .into_iter()
            .map(|(name, id)| (name.into(), id))
            .collect()
    })
}

/// The one value every item has, `None` when they differ or some have none.
fn common<'a>(values: impl Iterator<Item = Option<&'a SharedString>>) -> Option<String> {
    let mut values = values;
    let first = values.next()??;
    values
        .all(|value| value == Some(first))
        .then(|| first.to_string())
}

/// 所有者 or 组 on the remote side: a name or a number, with the names this
/// folder shows in a menu at the field's end.
struct IdField {
    input: Entity<InputState>,
    /// What the field showed at first: the items' one name, or empty when
    /// they differ.
    initial: String,
    /// Typed in or chosen from the menu: until then the ids stay as they are.
    touched: Rc<Cell<bool>>,
    known: Vec<(SharedString, u32)>,
    _subscription: Subscription,
}

impl IdField {
    fn new(
        initial: Option<String>,
        known: Vec<(SharedString, u32)>,
        window: &mut Window,
        cx: &mut Context<PropertiesForm>,
    ) -> Self {
        let initial = initial.unwrap_or_default();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t!("explorer.properties.mixed"))
                .default_value(initial.clone())
        });
        let touched = Rc::new(Cell::new(false));
        let subscription = cx.subscribe(&input, {
            let touched = touched.clone();
            move |_, _, event: &InputEvent, _| {
                if matches!(event, InputEvent::Change) {
                    touched.set(true);
                }
            }
        });
        Self {
            input,
            initial,
            touched,
            known,
            _subscription: subscription,
        }
    }

    /// What is typed, without the blanks around it.
    fn text(&self, cx: &App) -> String {
        self.input.read(cx).value().trim().to_string()
    }

    fn requested(&self, cx: &App) -> Result<Option<u32>, String> {
        requested_id(
            &self.text(cx),
            &self.initial,
            self.touched.get(),
            &self.known,
        )
    }

    /// The text, when it asks for a change.
    fn changed_text(&self, cx: &App) -> Option<String> {
        self.requested(cx).ok().flatten().map(|_| self.text(cx))
    }

    fn render(
        &self,
        label: SharedString,
        id: &'static str,
        menu_id: &'static str,
        tooltip: SharedString,
        cx: &App,
    ) -> impl IntoElement {
        let input = Input::new(&self.input)
            .id(id)
            .small()
            .aria_label(label.clone());
        let input = if self.known.is_empty() {
            input
        } else {
            let (state, known, current, touched) = (
                self.input.clone(),
                self.known.clone(),
                self.text(cx),
                self.touched.clone(),
            );
            input.suffix(
                Button::new(menu_id)
                    .ghost()
                    .xsmall()
                    .icon(IconName::ChevronDown)
                    .tooltip(tooltip)
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                        known.iter().fold(menu, |menu, (name, _)| {
                            let (state, name, touched) =
                                (state.clone(), name.clone(), touched.clone());
                            menu.item(
                                PopupMenuItem::new(name.clone())
                                    .checked(current == name.as_ref())
                                    .on_click(move |_, window, cx| {
                                        touched.set(true);
                                        state.update(cx, |input, cx| {
                                            input.set_value(name.clone(), window, cx)
                                        });
                                    }),
                            )
                        })
                    }),
            )
        };
        h_flex()
            .gap_3()
            .text_sm()
            .child(
                div()
                    .w_16()
                    .flex_shrink_0()
                    .text_color(cx.theme().muted_foreground)
                    .child(label),
            )
            .child(div().w_48().child(input))
    }
}

/// What 应用 asks for.
struct Request {
    edit: PermissionEdit,
    owner: OwnerEdit,
    recursive: bool,
    add_x_to_dirs: bool,
}

impl Request {
    fn is_empty(&self) -> bool {
        self.edit.is_empty() && !self.add_x_to_dirs && self.owner.is_empty()
    }
}

struct PropertiesForm {
    items: Vec<FileEntry>,
    location: String,
    remote: bool,
    draft: PermissionDraft,
    /// Links carry no permissions of their own; only the rest change.
    editable: bool,
    /// 所有者 and 组, on the remote side when every item but the links came
    /// with its numbers; otherwise they are only shown.
    owner: Option<IdField>,
    group: Option<IdField>,
    has_dirs: bool,
    recursive: bool,
    add_x_to_dirs: bool,
    octal: Entity<InputState>,
    _subscription: Subscription,
}

impl PropertiesForm {
    fn new(
        items: Vec<FileEntry>,
        listed: &[FileEntry],
        location: String,
        remote: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let modes: Vec<u32> = items
            .iter()
            .filter(|item| !item.is_link())
            .filter_map(|item| item.permissions)
            .collect();
        let draft = PermissionDraft::from_modes(&modes);
        let octal = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("—")
                .validate(|text, _| {
                    text.len() <= 3 && text.chars().all(|c| ('0'..='7').contains(&c))
                })
                .default_value(draft.octal())
        });
        let subscription = cx.subscribe_in(&octal, window, |this, input, event, _, cx| {
            if let InputEvent::Change = event
                && let Some(mode) = parse_octal(input.read(cx).value().as_ref())
            {
                this.draft.set_octal(mode);
                cx.notify();
            }
        });
        let targets: Vec<&FileEntry> = items.iter().filter(|item| !item.is_link()).collect();
        let owned = remote && !targets.is_empty() && targets.iter().all(|item| item.ids.is_some());
        let (owner, group) = if owned {
            let [owners, groups] = known_ids(listed);
            (
                Some(IdField::new(
                    common(targets.iter().map(|item| item.owner.as_ref())),
                    owners,
                    window,
                    cx,
                )),
                Some(IdField::new(
                    common(targets.iter().map(|item| item.group.as_ref())),
                    groups,
                    window,
                    cx,
                )),
            )
        } else {
            (None, None)
        };
        Self {
            has_dirs: items.iter().any(|item| item.kind == super::FileKind::Dir),
            editable: !modes.is_empty(),
            owner,
            group,
            items,
            location,
            remote,
            draft,
            recursive: false,
            add_x_to_dirs: true,
            octal,
            _subscription: subscription,
        }
    }

    fn row(label: SharedString, value: String, cx: &App) -> impl IntoElement {
        h_flex()
            .gap_3()
            .text_sm()
            .child(
                div()
                    .w_16()
                    .flex_shrink_0()
                    .text_color(cx.theme().muted_foreground)
                    .child(label),
            )
            .child(div().min_w_0().text_ellipsis().child(value))
    }

    /// What 应用 asks for; `Err` with a name this folder does not show.
    fn request(&self, cx: &App) -> Result<Request, String> {
        let id = |field: &Option<IdField>| match field {
            Some(field) => field.requested(cx),
            None => Ok(None),
        };
        let recursive = self.recursive && self.has_dirs;
        Ok(Request {
            edit: if self.editable {
                self.draft.edit()
            } else {
                PermissionEdit::new(0, 0)
            },
            owner: OwnerEdit::new(id(&self.owner)?, id(&self.group)?),
            recursive,
            add_x_to_dirs: self.editable && recursive && self.add_x_to_dirs,
        })
    }

    /// The confirmation a change of owner through subfolders needs.
    fn confirmation(&self, cx: &App) -> SharedString {
        let text = |field: &Option<IdField>| field.as_ref().and_then(|f| f.changed_text(cx));
        match (text(&self.owner), text(&self.group)) {
            (Some(owner), Some(group)) => t!(
                "explorer.properties.confirm_owner_and_group",
                owner = owner,
                group = group
            ),
            (Some(owner), None) => t!("explorer.properties.confirm_owner", owner = owner),
            (None, Some(group)) => t!("explorer.properties.confirm_group", group = group),
            (None, None) => SharedString::default(),
        }
    }

    /// One value when every item agrees, otherwise a note that they differ.
    fn shared(values: impl Iterator<Item = Option<String>>) -> String {
        let values: Vec<_> = values.collect();
        match values.first() {
            Some(first) if values.iter().all(|value| value == first) => {
                first.clone().unwrap_or_else(|| "—".into())
            }
            Some(_) => t!("explorer.properties.mixed").into(),
            None => "—".into(),
        }
    }
}

impl Render for PropertiesForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = if self.items.iter().any(FileEntry::is_dir) {
            "—".to_string()
        } else {
            let bytes: u64 = self.items.iter().map(|item| item.size).sum();
            tn!("explorer.properties.size", bytes, size = format_size(bytes)).into()
        };
        let classes = [
            t!("explorer.properties.class_owner"),
            t!("explorer.properties.class_group"),
            t!("explorer.properties.class_others"),
        ];
        let verbs = [
            t!("explorer.properties.read"),
            t!("explorer.properties.write"),
            t!("explorer.properties.execute"),
        ];
        let grid = v_flex()
            .gap_1()
            .children(classes.iter().enumerate().map(|(row, class)| {
                h_flex()
                    .gap_3()
                    .text_sm()
                    .child(div().w_16().flex_shrink_0().child(class.clone()))
                    .children(verbs.iter().enumerate().map(|(column, verb)| {
                        let index = row * 3 + column;
                        let bit = BITS[index];
                        Checkbox::new(("perm", index))
                            .label(verb.clone())
                            .small()
                            .checked(self.draft.is_checked(bit))
                            .disabled(!self.editable)
                            .on_change(cx.listener(move |this, checked: &bool, window, cx| {
                                this.draft.set_bit(bit, *checked);
                                let octal = this.draft.octal();
                                this.octal
                                    .update(cx, |input, cx| input.set_value(octal, window, cx));
                                cx.notify();
                            }))
                    }))
            }));
        v_flex()
            .gap_3()
            .child(Self::row(
                t!("explorer.properties.location"),
                self.location.clone(),
                cx,
            ))
            .child(Self::row(t!("explorer.column.size"), size, cx))
            .when(self.items.len() == 1, |this| {
                this.child(Self::row(
                    t!("explorer.column.modified"),
                    self.items[0]
                        .modified
                        .map(format_changed)
                        .unwrap_or_default(),
                    cx,
                ))
            })
            .when_some(
                self.owner.as_ref().zip(self.group.as_ref()),
                |this, (owner, group)| {
                    this.child(owner.render(
                        t!("explorer.column.owner"),
                        "owner-input",
                        "owner-menu",
                        t!("explorer.properties.owners_here"),
                        cx,
                    ))
                    .child(group.render(
                        t!("explorer.properties.group"),
                        "group-input",
                        "group-menu",
                        t!("explorer.properties.groups_here"),
                        cx,
                    ))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(t!("explorer.properties.id_note")),
                    )
                },
            )
            .when(self.remote && self.owner.is_none(), |this| {
                this.child(Self::row(
                    t!("explorer.column.owner"),
                    Self::shared(
                        self.items
                            .iter()
                            .map(|item| item.owner.as_ref().map(|o| o.to_string())),
                    ),
                    cx,
                ))
                .child(Self::row(
                    t!("explorer.properties.group"),
                    Self::shared(
                        self.items
                            .iter()
                            .map(|item| item.group.as_ref().map(|g| g.to_string())),
                    ),
                    cx,
                ))
            })
            .child(Separator::horizontal())
            .child(grid)
            .child(
                h_flex()
                    .gap_3()
                    .text_sm()
                    .child(
                        div()
                            .w_16()
                            .flex_shrink_0()
                            .child(t!("explorer.properties.octal")),
                    )
                    .child(
                        div().w_20().child(
                            Input::new(&self.octal)
                                .id("perm-octal")
                                .small()
                                .disabled(!self.editable),
                        ),
                    ),
            )
            .when(self.draft.has_mixed(), |this| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(t!("explorer.properties.mixed_note")),
                )
            })
            .when(!self.editable, |this| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(if self.items.iter().all(FileEntry::is_link) {
                            t!("explorer.properties.links")
                        } else {
                            t!("explorer.properties.unsupported")
                        }),
                )
            })
            .when(
                self.has_dirs && (self.editable || self.owner.is_some()),
                |this| {
                    this.child(
                        v_flex()
                            .gap_1()
                            .child(
                                Checkbox::new("perm-recursive")
                                    .label(t!("explorer.properties.recursive"))
                                    .small()
                                    .checked(self.recursive)
                                    .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                        this.recursive = *checked;
                                        cx.notify();
                                    })),
                            )
                            .when(self.editable, |this| {
                                this.child(
                                    Checkbox::new("perm-dir-x")
                                        .label(t!("explorer.properties.dir_x"))
                                        .small()
                                        .checked(self.add_x_to_dirs)
                                        .disabled(!self.recursive)
                                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                            this.add_x_to_dirs = *checked;
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
                },
            )
    }
}

impl ExplorerPanel {
    pub(super) fn open_properties(
        &mut self,
        remote: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pane = self.pane(remote).read(cx);
        let items = pane.selected_entries(cx);
        let listed = pane.listed_entries(cx);
        let location = pane.path();
        if items.is_empty() || !self.can_modify(remote, cx) || window.has_active_dialog(cx) {
            return;
        }
        let title = if let [item] = items.as_slice() {
            t!("explorer.properties.title_one", name = item.name)
        } else {
            tn!("explorer.properties.title_several", items.len())
        };
        let names: Vec<String> = items
            .iter()
            .filter(|item| !item.is_link())
            .map(|item| item.name.to_string())
            .collect();
        let confirm_title = if let [name] = names.as_slice() {
            t!("explorer.properties.confirm_title_one", name = name)
        } else {
            tn!("explorer.properties.confirm_title_several", names.len())
        };
        let form = cx.new(|cx| PropertiesForm::new(items, &listed, location, remote, window, cx));
        let sender = self.sender();
        let focus = window.focused(cx);
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(title.clone())
                // Closed by its buttons or Escape, not by a click beside it.
                .overlay_closable(false)
                .child(form.clone())
                .footer(commit_footer("commit", t!("explorer.properties.apply")))
                .on_ok({
                    let (form, sender, names) = (form.clone(), sender.clone(), names.clone());
                    let (focus, confirm_title) = (focus.clone(), confirm_title.clone());
                    move |_, window, cx| {
                        let request = match form.read(cx).request(cx) {
                            Ok(request) => request,
                            Err(name) => {
                                window.push_notification(
                                    form_error_notification(t!(
                                        "explorer.properties.unknown_id",
                                        name = name
                                    )),
                                    cx,
                                );
                                return false;
                            }
                        };
                        // Nothing to change: close without a round trip.
                        if request.is_empty() {
                            return true;
                        }
                        let confirm = request.recursive && !request.owner.is_empty();
                        let operation = PaneOperation::Properties {
                            names: names.clone(),
                            edit: request.edit,
                            owner: request.owner,
                            recursive: request.recursive,
                            add_x_to_dirs: request.add_x_to_dirs,
                        };
                        if confirm {
                            // Once this dialog has begun to close.
                            let description = form.read(cx).confirmation(cx);
                            let (sender, focus, title) =
                                (sender.clone(), focus.clone(), confirm_title.clone());
                            window.defer(cx, move |window, cx| {
                                confirm_owner_change(
                                    title,
                                    description,
                                    ExplorerCommand::Operate { remote, operation },
                                    sender,
                                    focus,
                                    window,
                                    cx,
                                )
                            });
                            return true;
                        }
                        sender.send(ExplorerCommand::Operate { remote, operation }, window, cx);
                        true
                    }
                })
                .on_close({
                    let focus = focus.clone();
                    move |_, window, cx| {
                        if let Some(focus) = &focus {
                            window.focus(focus, cx);
                        }
                    }
                })
        });
    }
}

/// A change of owner or group through subfolders, the one the user asked
/// for in 属性: confirmed before it goes, as nothing undoes it and a wrong
/// owner can lock a service or a user out of their own files.
fn confirm_owner_change(
    title: SharedString,
    description: SharedString,
    command: ExplorerCommand,
    sender: ExplorerSender,
    focus: Option<FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) {
    window.open_alert_dialog(cx, move |dialog, _, _| {
        dialog
            .title(title.clone())
            .description(description.clone())
            .button_props(
                DialogButtonProps::default()
                    .ok_text(t!("explorer.properties.confirm_change"))
                    .ok_variant(ButtonVariant::Danger)
                    .cancel_text(t!("common.cancel")),
            )
            .show_cancel(true)
            .on_cancel({
                let focus = focus.clone();
                move |_, window, cx| {
                    if let Some(focus) = &focus {
                        window.focus(focus, cx);
                    }
                    true
                }
            })
            .on_ok({
                let (sender, focus, command) = (sender.clone(), focus.clone(), command.clone());
                move |_, window, cx| {
                    sender.send(command.clone(), window, cx);
                    if let Some(focus) = &focus {
                        window.focus(focus, cx);
                    }
                    true
                }
            })
    });
}

#[cfg(test)]
mod tests {
    // Explicit imports: `gpui_kit::*` would shadow `#[test]`.
    use super::{PermissionDraft, parse_octal, requested_id};
    use crate::sftp::PermissionEdit;

    #[test]
    fn one_item_edits_exactly_what_the_user_changed() {
        let mut draft = PermissionDraft::from_modes(&[0o100_644]);
        assert_eq!(draft.octal(), "644");
        assert!(!draft.has_mixed());
        draft.set_bit(0o100, true);
        assert_eq!(draft.octal(), "744");
        assert_eq!(draft.edit(), PermissionEdit::new(0o100, 0));
        draft.set_octal(0o600);
        assert_eq!(draft.edit(), PermissionEdit::exact(0o600));
        assert_eq!(
            draft.edit().apply(0o104_755, false, false),
            0o104_600,
            "setuid stays"
        );
    }

    #[test]
    fn differing_bits_stay_per_item_until_touched() {
        let mut draft = PermissionDraft::from_modes(&[0o644, 0o755]);
        assert!(draft.is_checked(0o400) && !draft.is_mixed(0o400));
        assert!(draft.is_mixed(0o100) && !draft.is_checked(0o100));
        assert_eq!(draft.octal(), "", "the octal field cannot show a mix");
        draft.set_bit(0o002, true);
        let edit = draft.edit();
        assert_eq!(edit.apply(0o644, false, false), 0o646);
        assert_eq!(edit.apply(0o755, false, false), 0o757);
        draft.set_bit(0o100, false);
        assert!(!draft.has_mixed() || draft.is_mixed(0o010));
    }

    #[test]
    fn directories_can_gain_search_where_they_can_be_read() {
        let edit = PermissionEdit::exact(0o644);
        assert_eq!(edit.apply(0o40_700, true, true), 0o40_755);
        assert_eq!(edit.apply(0o40_700, true, false), 0o40_644);
        assert_eq!(edit.apply(0o100_700, false, true), 0o100_644);
    }

    #[test]
    fn an_owner_is_a_name_shown_here_or_a_number() {
        let known = [("root".into(), 0), ("www-data".into(), 33)];
        assert_eq!(requested_id("www-data", "root", true, &known), Ok(Some(33)));
        assert_eq!(requested_id("1000", "root", true, &known), Ok(Some(1000)));
        assert_eq!(
            requested_id("root", "root", false, &known),
            Ok(None),
            "left alone"
        );
        assert_eq!(
            requested_id("root", "root", true, &known),
            Ok(Some(0)),
            "asked for again, for the items inside"
        );
        assert_eq!(
            requested_id("", "", true, &known),
            Ok(None),
            "left as they differ"
        );
        assert_eq!(
            requested_id("nginx", "root", true, &known),
            Err("nginx".to_string()),
            "a name this folder doesn't show"
        );
    }

    #[test]
    fn only_three_octal_digits_parse() {
        assert_eq!(parse_octal("755"), Some(0o755));
        assert_eq!(parse_octal("75"), None);
        assert_eq!(parse_octal("7555"), None);
    }
}
