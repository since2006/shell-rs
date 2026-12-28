use std::rc::Rc;

use gpui_kit::base::{Radio, RadioGroup};
use gpui_kit::component::{ActiveTheme as _, Sizable, Size, tooltip::Tooltip};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

type ChangeHandler = Rc<dyn Fn(&usize, &mut Window, &mut App)>;

/// One choice out of a few, side by side in one track, the chosen one
/// standing out as a raised block: a segmented control, for a form's choice
/// between ways of doing the same thing (密码 / 使用凭据 / 无密码).
///
/// Behavior comes from gpui-base's radio group: activation by pointer, Enter
/// or Space, a tab stop per segment, and the radio group's semantics for
/// assistive technology. This owns only the look. Each segment's element id
/// is its position, as with gpui-component's `RadioGroup`, so tests reach
/// one with `within(group).click(1usize)`.
#[derive(IntoElement)]
pub struct SegmentedControl {
    id: ElementId,
    segments: Vec<Segment>,
    selected: Option<usize>,
    on_change: Option<ChangeHandler>,
    size: Size,
    compact: bool,
}

/// One segment of a [`SegmentedControl`].
pub struct Segment {
    label: SharedString,
    prefix: Option<AnyElement>,
    icon_only: bool,
    disabled: bool,
    /// What an icon alone does not say, or why a disabled segment cannot be
    /// chosen.
    tooltip: Option<SharedString>,
}

impl Segment {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            prefix: None,
            icon_only: false,
            disabled: false,
            tooltip: None,
        }
    }

    /// A segment that shows `icon` alone. `label` is its accessible name;
    /// give it a tooltip too.
    pub fn icon(label: impl Into<SharedString>, icon: impl IntoElement) -> Self {
        Self {
            icon_only: true,
            ..Self::new(label).prefix(icon)
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A visual beside the label; the label remains the accessible name.
    pub fn prefix(mut self, prefix: impl IntoElement) -> Self {
        self.prefix = Some(prefix.into_any_element());
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }
}

impl FluentBuilder for Segment {}

impl SegmentedControl {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            segments: Vec::new(),
            selected: None,
            on_change: None,
            size: Size::Medium,
            compact: false,
        }
    }

    pub fn selected_index(mut self, index: Option<usize>) -> Self {
        self.selected = index;
        self
    }

    /// Fit each segment to its content with less horizontal padding.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// Handle a request to choose the segment at an index. The value is
    /// controlled: the owner stores it and renders it back.
    pub fn on_change(mut self, handler: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    pub fn segments(mut self, segments: impl IntoIterator<Item = Segment>) -> Self {
        self.segments.extend(segments);
        self
    }
}

/// Medium, as tall as a form's other controls; small as a right-sidebar
/// tool's tabs; extra small as a small button, beside one, for icons.
impl Sizable for SegmentedControl {
    fn with_size(mut self, size: impl Into<Size>) -> Self {
        self.size = size.into();
        self
    }
}

impl RenderOnce for SegmentedControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        // The chosen block sits this far inside the track, its corners
        // rounded on the same centre as the track's.
        let inset = rems(0.125);
        let inner_radius = (theme.radius - inset.to_pixels(window.rem_size())).max(px(0.));
        // The chosen block's edge, a step stronger than the track's: its
        // fill is barely darker than the track, so the edge carries it. Mixed
        // from the theme rather than picked, so it is a step darker on a light
        // theme and a step lighter on a dark one. 8% of the text colour takes
        // the default light border from neutral-200 to about neutral-300.
        let edge = theme.border.blend(theme.foreground.opacity(0.08));
        let total = self.segments.len();
        let selected = self.selected;
        let on_change = self.on_change;
        let compact = self.compact;

        RadioGroup::new(self.id)
            .axis(Axis::Horizontal)
            .flex()
            .when(!compact, |track| track.w_full())
            .map(|track| match self.size {
                Size::XSmall => track.h_6(),
                Size::Small => track.h_7(),
                _ => track.h_8(),
            })
            .p(inset)
            .gap(inset)
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(crate::terminal::TerminalBackground::surface(
                theme.background,
                cx,
            ))
            .children(self.segments.into_iter().enumerate().map(|(ix, segment)| {
                let checked = selected == Some(ix);
                let hoverable = !checked && !segment.disabled;
                Radio::new(ix)
                    .checked(checked)
                    .disabled(segment.disabled)
                    .accessibility_label(segment.label.clone())
                    .set_position(ix + 1, total)
                    .map(|radio| {
                        if compact {
                            radio.flex_none()
                        } else {
                            radio.flex_1().min_w_0()
                        }
                    })
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .px_2()
                    .when(compact, |radio| radio.px_1p5())
                    .rounded(inner_radius)
                    // Every segment has the border, so choosing one
                    // moves nothing.
                    .border_1()
                    .border_color(theme.transparent)
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .styles(|styles| {
                        styles
                            .checked(|style| {
                                style
                                    .bg(theme.accent)
                                    .border_color(edge)
                                    .text_color(theme.foreground)
                                    .shadow_xs()
                            })
                            .disabled(|style| style.opacity(0.5))
                    })
                    // Half of what choosing it would show.
                    .when(hoverable, |radio| {
                        radio.hover(|style| {
                            style
                                .bg(theme.accent.opacity(0.5))
                                .text_color(theme.foreground)
                        })
                    })
                    .focus_visible(|style| style.border_color(theme.ring))
                    // A click chooses without taking the keyboard from
                    // where it was, as gpui-component's radios do.
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .when_some(on_change.clone(), |radio, on_change| {
                        radio.on_change(move |_, _, window, cx| on_change(&ix, window, cx))
                    })
                    .when_some(segment.tooltip, |radio, tooltip| {
                        radio.tooltip(move |window, cx| {
                            Tooltip::new(tooltip.clone()).build(window, cx)
                        })
                    })
                    .when_some(segment.prefix, |radio, prefix| radio.child(prefix))
                    .when(!segment.icon_only, |radio| {
                        radio.child(div().truncate().child(segment.label))
                    })
            }))
    }
}
