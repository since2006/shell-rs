//! 代理服务器: the server 手动设置 sends ShellRS's own requests through. 测试,
//! in the footer, reads the update manifest through what the form holds.

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IndexPath, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogAction, DialogClose, DialogFooter},
    form::{Field, Form},
    h_flex,
    input::{Input, InputContentType, InputEvent, InputState},
    select::{Select, SelectEvent, SelectState},
    spinner::Spinner,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use zeroize::Zeroizing;

use super::{AppProxy, ProxyProtocol, ProxyServer, ProxyServerError};
use crate::app::CatalogIcon;
use crate::i18n::t;
use crate::shared::{dismiss_form_error, form_error_notification, parse_port};

/// Tries a proxy, off the UI thread: the error says why it does not work.
pub type ProxyTester = Arc<dyn Fn(AppProxy) -> Result<(), String> + Send + Sync>;

/// What the form was saved with.
pub struct ProxySaved {
    pub server: ProxyServer,
    /// The password to use from now on (`Some(None)` for none), or `None`
    /// to keep the one saved, which the form had not read yet.
    pub password: Option<Option<Zeroizing<String>>>,
}

#[derive(Clone, Debug, PartialEq)]
enum Status {
    Idle,
    Testing,
    Passed,
    Failed(SharedString),
}

pub struct ProxyForm {
    protocol: Entity<SelectState<Vec<SharedString>>>,
    host: Entity<InputState>,
    port: Entity<InputState>,
    user: Entity<InputState>,
    password: Entity<InputState>,
    /// Whether the password saved has been read, if there is one. Until
    /// then an empty field does not mean the user cleared it.
    password_loaded: bool,
    proxy: AppProxy,
    tester: ProxyTester,
    status: Status,
    test: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl ProxyForm {
    fn new(
        server: Option<ProxyServer>,
        proxy: AppProxy,
        tester: ProxyTester,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let server = server.unwrap_or_default();
        let has_login = server.user.is_some();
        let selected = ProxyProtocol::ALL
            .iter()
            .position(|protocol| *protocol == server.protocol)
            .unwrap_or_default();
        let protocol = cx.new(|cx| {
            SelectState::new(
                ProxyProtocol::ALL.map(ProxyProtocol::label).to_vec(),
                Some(IndexPath::new(selected)),
                window,
                cx,
            )
        });
        let mut input = |value: String, placeholder: SharedString| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .default_value(value)
            })
        };
        let host = input(server.host, t!("host.dialog.proxy_host_placeholder"));
        let port = match server.port {
            0 => String::new(),
            port => port.to_string(),
        };
        let port = input(port, SharedString::default());
        let user = input(server.user.unwrap_or_default(), SharedString::default());
        let password = cx.new(|cx| InputState::new(window, cx).masked(true));
        // A result stands for what was tested, not for what is typed since.
        let mut subscriptions: Vec<Subscription> = [&host, &port, &user, &password]
            .into_iter()
            .map(|input| {
                cx.subscribe(input, |this, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.forget_test(cx);
                    }
                })
            })
            .collect();
        subscriptions.push(cx.subscribe(
            &protocol,
            |this, _, _: &SelectEvent<Vec<SharedString>>, cx| this.forget_test(cx),
        ));
        let this = Self {
            protocol,
            host,
            port,
            user,
            password,
            password_loaded: !has_login,
            proxy,
            tester,
            status: Status::Idle,
            test: None,
            _subscriptions: subscriptions,
        };
        if has_login {
            this.load_password(window, cx);
        }
        this
    }

    /// Read the password saved, off the UI thread. One typed meanwhile
    /// stays.
    fn load_password(&self, window: &mut Window, cx: &mut Context<Self>) {
        let proxy = self.proxy.clone();
        cx.spawn_in(window, async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move { proxy.password() })
                .await;
            let Ok(saved) = read else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.password_loaded = true;
                if let Some(saved) = saved
                    && this.password.read(cx).value().is_empty()
                {
                    this.password.update(cx, |input, cx| {
                        input.set_value(saved.as_str().to_owned(), window, cx)
                    });
                }
            });
        })
        .detach();
    }

    fn forget_test(&mut self, cx: &mut Context<Self>) {
        self.test = None;
        self.status = Status::Idle;
        cx.notify();
    }

    /// What the form holds, or what to put right.
    fn saved(&self, cx: &App) -> Result<ProxySaved, SharedString> {
        let protocol = self
            .protocol
            .read(cx)
            .selected_index(cx)
            .and_then(|ix| ProxyProtocol::ALL.get(ix.row).copied())
            .unwrap_or_default();
        let user = self.user.read(cx).value().trim().to_string();
        let password = self.password.read(cx).value().to_string();
        let server = ProxyServer {
            protocol,
            host: self.host.read(cx).value().trim().to_string(),
            port: parse_port(self.port.read(cx).value().trim()).unwrap_or(0),
            user: (!user.is_empty()).then_some(user),
        };
        server.check().map_err(|error| match error {
            ProxyServerError::NoHost => t!("network.proxy.no_host"),
            ProxyServerError::BadHost => t!("network.proxy.bad_host"),
            ProxyServerError::BadPort => t!("network.proxy.bad_port"),
        })?;
        if server.user.is_none() && !password.is_empty() {
            return Err(t!("host.dialog.proxy_password_needs_user"));
        }
        let password = match (&server.user, password.is_empty()) {
            (_, false) => Some(Some(Zeroizing::new(password))),
            (Some(_), true) if !self.password_loaded => None,
            (_, true) => Some(None),
        };
        Ok(ProxySaved { server, password })
    }

    /// 测试.
    fn run_test(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.status == Status::Testing {
            return;
        }
        let ProxySaved { server, password } = match self.saved(cx) {
            Ok(saved) => saved,
            Err(error) => {
                window.push_notification(form_error_notification(error), cx);
                return;
            }
        };
        let (proxy, tester) = (self.proxy.clone(), self.tester.clone());
        self.status = Status::Testing;
        self.test = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let password = match password {
                        Some(password) => password,
                        None => proxy.password().map_err(|error| {
                            t!("network.proxy.password_unreadable", error = error).to_string()
                        })?,
                    };
                    tester(AppProxy::through(server, password))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.status = match result {
                    Ok(()) => Status::Passed,
                    Err(error) => Status::Failed(error.into()),
                };
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn status_line(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let (text, color) = match &self.status {
            Status::Idle => return None,
            Status::Testing => (t!("network.proxy.testing"), cx.theme().muted_foreground),
            Status::Passed => (t!("network.proxy.test_passed"), cx.theme().success),
            Status::Failed(error) => (error.clone(), cx.theme().danger),
        };
        Some(
            h_flex()
                .id("proxy-test-result")
                .test_support()
                .aria_label(text.clone())
                .gap_2()
                .text_sm()
                .text_color(color)
                .when(self.status == Status::Testing, |line| {
                    line.child(Spinner::new().small())
                })
                .child(div().min_w_0().child(text)),
        )
    }
}

impl Render for ProxyForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .w_full()
            .gap_3()
            .child(
                Form::new()
                    .columns(4)
                    .child(
                        Field::new()
                            .label(t!("host.dialog.proxy_kind"))
                            .col_span(4)
                            .child(
                                Select::new(&self.protocol)
                                    .id("proxy-protocol")
                                    .small()
                                    .accessibility_label(t!("host.dialog.proxy_kind")),
                            ),
                    )
                    .child(
                        Field::new()
                            .label(t!("host.dialog.proxy_address"))
                            .required(true)
                            .col_span(3)
                            .child(Input::new(&self.host).id("proxy-host").small()),
                    )
                    .child(
                        Field::new()
                            .label(t!("host.dialog.port"))
                            .required(true)
                            .child(Input::new(&self.port).id("proxy-port").small()),
                    )
                    .child(
                        Field::new()
                            .label(t!("host.dialog.user"))
                            .col_span(2)
                            .child(Input::new(&self.user).id("proxy-user").small()),
                    )
                    .child(
                        Field::new()
                            .label(t!("host.dialog.password"))
                            .col_span(2)
                            .child(
                                Input::new(&self.password)
                                    .id("proxy-password")
                                    .small()
                                    .mask_toggle()
                                    .content_type(InputContentType::Password),
                            ),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(t!("network.proxy.note")),
            )
            .children(self.status_line(cx))
    }
}

/// Ask for the proxy server, starting from `server`. `on_save` runs with
/// what the user saved.
pub fn open_proxy_dialog(
    server: Option<ProxyServer>,
    proxy: AppProxy,
    tester: ProxyTester,
    on_save: impl Fn(ProxySaved, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let form = cx.new(|cx| ProxyForm::new(server, proxy, tester, window, cx));
    let on_save = Rc::new(on_save);
    window.open_dialog(cx, {
        let form = form.clone();
        move |dialog, _, cx| {
            let (form, on_save) = (form.clone(), on_save.clone());
            dialog
                .title(t!("network.proxy.server"))
                .overlay_closable(false)
                .child(form.clone())
                .footer(form_footer(&form, cx))
                .on_ok(move |_, window, cx| {
                    let saved = form.read(cx).saved(cx);
                    match saved {
                        Ok(saved) => {
                            on_save(saved, window, cx);
                            true
                        }
                        Err(error) => {
                            window.push_notification(form_error_notification(error), cx);
                            false
                        }
                    }
                })
                .on_close(|_, window, cx| dismiss_form_error(window, cx))
        }
    });
    let host = form.read(cx).host.clone();
    host.update(cx, |host, cx| host.focus(window, cx));
}

/// 测试 on the left, 「取消」 and 「保存」 on the right, as in 新建主机.
fn form_footer(form: &Entity<ProxyForm>, cx: &App) -> DialogFooter {
    let testing = form.read(cx).status == Status::Testing;
    DialogFooter::new()
        .w_full()
        .justify_between()
        .child(
            Button::new("proxy-test")
                .label(t!("network.proxy.test"))
                .icon(CatalogIcon::Plug)
                .small()
                .loading(testing)
                .disabled(testing)
                .on_click({
                    let form = form.clone();
                    move |_, window, cx| form.update(cx, |form, cx| form.run_test(window, cx))
                }),
        )
        .child(
            h_flex()
                .gap_2()
                .child(
                    DialogClose::new()
                        .child(Button::new("cancel").label(t!("common.cancel")).small()),
                )
                .child(
                    DialogAction::new().child(
                        Button::new("commit")
                            .primary()
                            .label(t!("common.save"))
                            .small(),
                    ),
                ),
        )
}
