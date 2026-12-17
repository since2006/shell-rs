//! 从 JumpServer 同步: reads every organization a saved source's account
//! can see and brings the hosts entered through that source in line with
//! the bastion: new assets become hosts (with the first account, as the
//! import wizard picks them), existing hosts follow their asset's address,
//! port, account and system, and hosts whose asset, account or organization
//! is gone (or disabled) are removed. The changes are shown first and only
//! made when the user confirms; anything whose organization or asset could
//! not be read is left as it is.

use std::cmp::Ordering as CmpOrdering;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogAction, DialogClose, DialogFooter},
    h_flex,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::*;

use crate::host::{
    AuthKind, Host, HostDraft, HostId, HostOs, HostStore, JumpServerAuth, JumpServerRoute,
    JumpServerServerId, Route, host_os_of_platform, secret_error,
};
use crate::i18n::{UiLocale, t};
use crate::secrets::{SecretRef, SharedSecretStore};

use super::fetch::{
    AccountRow, AssetRow, Auth, Credentials, JumpServerFetch, OrgChoice, Read, Reading,
};

/// What a sync did, for the workspace to count and report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncOutcome {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    /// Whether some of it did not reach the database: reported on its own,
    /// so the sync does not also claim success.
    pub failed: bool,
}

/// What runs once a sync has been applied.
pub type SyncHandler = Rc<dyn Fn(SyncOutcome, &mut Window, &mut App)>;

struct SourceOption {
    id: JumpServerServerId,
    name: SharedString,
}

struct NewHost {
    name: SharedString,
    draft: HostDraft,
    /// The group path it is placed in, as the tree names it.
    group: String,
    os: Option<HostOs>,
}

struct UpdatedHost {
    id: HostId,
    name: SharedString,
    draft: HostDraft,
    /// The system the bastion now names, when it differs.
    os: Option<HostOs>,
}

struct RemovedHost {
    id: HostId,
    name: SharedString,
}

struct SyncPlan {
    source_name: SharedString,
    added: Vec<NewHost>,
    updated: Vec<UpdatedHost>,
    removed: Vec<RemovedHost>,
    /// How many existing hosts were left as they are because their
    /// organization or asset could not be read.
    unread: usize,
}

impl SyncPlan {
    fn has_changes(&self) -> bool {
        !self.added.is_empty() || !self.updated.is_empty() || !self.removed.is_empty()
    }
}

/// One organization's read, as the sync collects it.
struct OrgData {
    org: Option<OrgChoice>,
    nodes: HashMap<String, String>,
    assets: Vec<AssetRow>,
    details: HashMap<String, Result<AssetRow, ()>>,
    failed: bool,
}

enum SyncStep {
    Choose {
        error: Option<SharedString>,
    },
    Reading {
        name: SharedString,
    },
    Preview(SyncPlan),
    Failed {
        source: JumpServerServerId,
        message: SharedString,
    },
}

#[derive(Clone, Copy)]
enum StepKind {
    Choose,
    Reading,
    Preview { has_changes: bool },
    Failed { source: JumpServerServerId },
}

/// How a saved source logs in to its bastion: the keychain entry and the
/// plain parts a background read needs.
struct SourceLogin {
    secret: SecretRef,
    base_url: String,
    auth: LoginKind,
}

enum LoginKind {
    Password(String),
    AccessKey(String),
}

pub struct JumpServerSyncDialog {
    store: Entity<HostStore>,
    fetcher: Arc<dyn JumpServerFetch>,
    on_synced: SyncHandler,
    sources: Vec<SourceOption>,
    step: SyncStep,
    /// Set when the dialog closes or another read starts: a read in flight
    /// stops between assets and writes nothing more.
    stop: Arc<AtomicBool>,
    _reads: Vec<Task<()>>,
    _locale: Subscription,
}

impl Drop for JumpServerSyncDialog {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl JumpServerSyncDialog {
    fn new(
        store: Entity<HostStore>,
        fetcher: Arc<dyn JumpServerFetch>,
        on_synced: SyncHandler,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let locale = cx.observe_global_in::<UiLocale>(
            window,
            |_: &mut Self, _: &mut Window, cx: &mut Context<Self>| cx.notify(),
        );
        let sources = store
            .read(cx)
            .jumpserver_servers()
            .iter()
            .map(|server| SourceOption {
                id: server.id,
                name: server.name.clone(),
            })
            .collect();
        let mut this = Self {
            store,
            fetcher,
            on_synced,
            sources,
            step: SyncStep::Choose { error: None },
            stop: Arc::new(AtomicBool::new(false)),
            _reads: Vec::new(),
            _locale: locale,
        };
        if let [only] = this.sources.as_slice() {
            let id = only.id;
            this.start_read(id, cx);
        }
        this
    }

    fn step_kind(&self) -> StepKind {
        match &self.step {
            SyncStep::Choose { .. } => StepKind::Choose,
            SyncStep::Reading { .. } => StepKind::Reading,
            SyncStep::Preview(plan) => StepKind::Preview {
                has_changes: plan.has_changes(),
            },
            SyncStep::Failed { source, .. } => StepKind::Failed { source: *source },
        }
    }

    /// Read every organization of `source` on the background executor and
    /// come back with what a sync would change.
    fn start_read(&mut self, source_id: JumpServerServerId, cx: &mut Context<Self>) {
        self.stop.store(true, Ordering::Relaxed);
        let Some(server) = self.store.read(cx).jumpserver_server(source_id).cloned() else {
            self.step = SyncStep::Failed {
                source: source_id,
                message: t!("jumpserver.sync.source_missing"),
            };
            cx.notify();
            return;
        };
        let name = server.name.clone();
        let login = SourceLogin {
            secret: server.secret(),
            base_url: server.base_url.to_string(),
            auth: match &server.auth {
                JumpServerAuth::Password { username } => LoginKind::Password(username.to_string()),
                JumpServerAuth::AccessKey { id } => LoginKind::AccessKey(id.to_string()),
            },
        };
        let secrets = self.store.read(cx).secrets();
        let fetcher = self.fetcher.clone();
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = stop.clone();
        self.step = SyncStep::Reading { name: name.clone() };
        self._reads.clear();
        self._reads.push(cx.spawn(async move |this, cx| {
            let orgs_fetcher = fetcher.clone();
            let prepared = cx
                .background_spawn(async move {
                    let credentials = resolve_login(&secrets, &login)?;
                    let orgs = orgs_fetcher
                        .orgs(credentials.clone())
                        .await
                        .map_err(|error| error.message())?;
                    Ok::<_, SharedString>((credentials, orgs))
                })
                .await;
            let (credentials, orgs) = match prepared {
                Ok(prepared) => prepared,
                Err(message) => {
                    if !stop.load(Ordering::Relaxed) {
                        this.update(cx, move |this, cx| this.failed(source_id, message, cx))
                            .ok();
                    }
                    return;
                }
            };
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let org_keys: Vec<Option<OrgChoice>> = if orgs.is_empty() {
                // The bastion named no organization: the session's own.
                vec![None]
            } else {
                orgs.iter().cloned().map(Some).collect()
            };
            let mut data = Vec::with_capacity(org_keys.len());
            // A few organizations are read at once; each blocks a
            // background worker on its bastion for the whole read.
            for chunk in org_keys.chunks(3) {
                let mut tasks = Vec::with_capacity(chunk.len());
                for org in chunk {
                    let fetcher = fetcher.clone();
                    let credentials = credentials.clone();
                    let stop = stop.clone();
                    let org = org.clone();
                    tasks.push(cx.background_spawn(async move {
                        fetch_org(fetcher, credentials, org, stop).await
                    }));
                }
                for task in tasks {
                    data.push(task.await);
                }
            }
            if !stop.load(Ordering::Relaxed) {
                this.update(cx, move |this, cx| {
                    this.read_done(source_id, name, orgs, data, cx)
                })
                .ok();
            }
        }));
        cx.notify();
    }

    fn failed(
        &mut self,
        source: JumpServerServerId,
        message: SharedString,
        cx: &mut Context<Self>,
    ) {
        self.step = SyncStep::Failed { source, message };
        cx.notify();
    }

    fn read_done(
        &mut self,
        source: JumpServerServerId,
        name: SharedString,
        orgs: Vec<OrgChoice>,
        data: Vec<OrgData>,
        cx: &mut Context<Self>,
    ) {
        let plan = {
            let store = self.store.read(cx);
            plan_sync(store, source, name.clone(), &orgs, &data)
        };
        self.step = SyncStep::Preview(plan);
        cx.notify();
    }

    /// Apply the plan on the preview. Returns whether the dialog closes.
    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let plan = match std::mem::replace(&mut self.step, SyncStep::Choose { error: None }) {
            SyncStep::Preview(plan) => plan,
            other => {
                self.step = other;
                return false;
            }
        };
        if !plan.has_changes() {
            self.step = SyncStep::Preview(plan);
            return false;
        }
        let (added, updated, removed) = (plan.added.len(), plan.updated.len(), plan.removed.len());
        let store = self.store.clone();
        let (_, failures) = store.update(cx, |store, cx| {
            store.capture_failures(cx, |store, cx| {
                store.in_one_transaction(cx, |store, cx| {
                    for new in &plan.added {
                        let group = store
                            .resolve_group_path(&new.group)
                            .ok()
                            .and_then(|group| store.place_group(group, cx));
                        let mut draft = new.draft.clone();
                        draft.group = group;
                        if let Ok(draft) = draft.validated() {
                            let id = store.insert(draft, cx);
                            if let Some(os) = new.os {
                                store.set_host_os(id, Some(os), cx);
                            }
                        }
                    }
                    for update in &plan.updated {
                        store.update(update.id, update.draft.clone(), cx);
                        if let Some(os) = update.os {
                            store.set_host_os(update.id, Some(os), cx);
                        }
                    }
                    for removed in &plan.removed {
                        store.remove(removed.id, cx);
                    }
                });
            })
        });
        let outcome = SyncOutcome {
            added,
            updated,
            removed,
            failed: !failures.is_empty(),
        };
        (self.on_synced)(outcome, window, cx);
        true
    }
}

impl Render for JumpServerSyncDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let body = match &self.step {
            SyncStep::Choose { error } => self.render_choose(error.clone(), muted, cx),
            SyncStep::Reading { name, .. } => v_flex()
                .id("jms-sync-reading")
                .test_support()
                .gap_3()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(Spinner::new().small())
                        .child(
                            div()
                                .id("jms-sync-reading-text")
                                .test_support()
                                .aria_label(t!("jumpserver.sync.reading", name = name.clone()))
                                .text_sm()
                                .child(t!("jumpserver.sync.reading", name = name.clone())),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(t!("jumpserver.sync.reading_hint")),
                )
                .into_any_element(),
            SyncStep::Preview(plan) => self.render_preview(plan, muted, cx),
            SyncStep::Failed { message, .. } => v_flex()
                .id("jms-sync-failed")
                .test_support()
                .gap_2()
                .child(
                    div()
                        .id("jms-sync-error")
                        .test_support()
                        .aria_label(message.clone())
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(message.clone()),
                )
                .into_any_element(),
        };
        v_flex().gap_3().w_full().child(body)
    }
}

impl JumpServerSyncDialog {
    fn render_choose(
        &self,
        error: Option<SharedString>,
        muted: Hsla,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut view = v_flex().id("jms-sync-choose").test_support().gap_2().child(
            div()
                .text_sm()
                .text_color(muted)
                .child(t!("jumpserver.sync.choose")),
        );
        if self.sources.is_empty() {
            let message = t!("jumpserver.sync.no_sources");
            view = view.child(
                div()
                    .id("jms-sync-empty")
                    .test_support()
                    .aria_label(message.clone())
                    .text_sm()
                    .child(message),
            );
        } else {
            let buttons = self
                .sources
                .iter()
                .enumerate()
                .map(|(ix, source)| {
                    let id = source.id;
                    Button::new(("jms-sync-source", ix))
                        .outline()
                        .w_full()
                        .label(source.name.clone())
                        .on_click(cx.listener(move |this, _, _, cx| this.start_read(id, cx)))
                        .into_any_element()
                })
                .collect::<Vec<_>>();
            view = view.child(
                v_flex()
                    .id("jms-sync-sources")
                    .test_support()
                    .gap_1()
                    .children(buttons),
            );
        }
        if let Some(error) = error {
            view = view.child(
                div()
                    .id("jms-sync-error")
                    .test_support()
                    .aria_label(error.clone())
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(error),
            );
        }
        view.into_any_element()
    }

    fn render_preview(&self, plan: &SyncPlan, muted: Hsla, cx: &mut Context<Self>) -> AnyElement {
        let summary = if plan.has_changes() {
            t!(
                "jumpserver.sync.summary",
                added = plan.added.len().to_string(),
                updated = plan.updated.len().to_string(),
                removed = plan.removed.len().to_string()
            )
            .to_string()
        } else {
            t!("jumpserver.sync.up_to_date").to_string()
        };
        let mut view = v_flex()
            .id("jms-sync-preview")
            .test_support()
            .gap_3()
            .child(div().text_sm().text_color(muted).child(t!(
                "jumpserver.sync.source",
                name = plan.source_name.clone()
            )))
            .child(
                div()
                    .id("jms-sync-summary")
                    .test_support()
                    .aria_label(summary.clone())
                    .text_sm()
                    .child(summary),
            );
        if plan.unread > 0 {
            let note = t!("jumpserver.sync.unread", count = plan.unread.to_string()).to_string();
            view = view.child(
                div()
                    .id("jms-sync-unread")
                    .test_support()
                    .aria_label(note.clone())
                    .text_xs()
                    .text_color(cx.theme().warning)
                    .child(note),
            );
        }
        if plan.has_changes() {
            let (success, warning, danger) =
                (cx.theme().success, cx.theme().warning, cx.theme().danger);
            let foreground = cx.theme().foreground;
            let line = |sign: &'static str, name: SharedString, color: Hsla| -> AnyElement {
                h_flex()
                    .gap_2()
                    .text_sm()
                    .child(div().w(rems(1.)).text_color(color).child(sign))
                    .child(div().text_color(foreground).child(name))
                    .into_any_element()
            };
            let lines = plan
                .added
                .iter()
                .map(|host| line("+", host.name.clone(), success))
                .chain(
                    plan.updated
                        .iter()
                        .map(|host| line("~", host.name.clone(), warning)),
                )
                .chain(
                    plan.removed
                        .iter()
                        .map(|host| line("-", host.name.clone(), danger)),
                )
                .collect::<Vec<_>>();
            view = view.child(
                v_flex()
                    .id("jms-sync-changes")
                    .test_support()
                    .max_h(rems(14.))
                    .overflow_y_scroll()
                    .gap_1()
                    .children(lines),
            );
        }
        view.into_any_element()
    }
}

/// Open the sync dialog, reading through `fetcher`. Once the user confirms,
/// the outcome goes to `on_synced`, and focus goes back to `return_focus`.
pub fn open_jumpserver_sync_dialog(
    store: Entity<HostStore>,
    fetcher: Arc<dyn JumpServerFetch>,
    on_synced: SyncHandler,
    return_focus: FocusHandle,
    window: &mut Window,
    cx: &mut App,
) {
    let view = cx.new(|cx| JumpServerSyncDialog::new(store, fetcher, on_synced, window, cx));
    window.open_dialog(cx, move |dialog, window, cx| {
        let viewport = window.viewport_size();
        let return_focus = return_focus.clone();
        let step = view.read(cx).step_kind();
        let dialog = dialog
            .title(t!("jumpserver.sync.title"))
            .w(rems(64.)
                .to_pixels(window.rem_size())
                .min(viewport.width * 0.94))
            .margin_top(viewport.height * 0.05)
            .max_h(viewport.height * 0.9)
            .overlay_closable(false)
            .child(view.clone());
        let cancel = DialogClose::new().trigger(|button| button.label(t!("common.cancel")));
        let footer = match step {
            StepKind::Preview { has_changes } => DialogFooter::new().child(cancel).child(
                DialogAction::new().child(
                    Button::new("jms-sync-commit")
                        .primary()
                        .label(t!("jumpserver.sync.commit"))
                        .disabled(!has_changes),
                ),
            ),
            StepKind::Failed { source } => {
                let view = view.clone();
                DialogFooter::new().child(cancel).child(
                    DialogAction::new().child(
                        Button::new("jms-sync-retry")
                            .primary()
                            .label(t!("jumpserver.sync.retry"))
                            .on_click(move |_, _, cx| {
                                view.update(cx, |view, cx| view.start_read(source, cx));
                            }),
                    ),
                )
            }
            StepKind::Choose | StepKind::Reading => DialogFooter::new().child(cancel),
        };
        let view_commit = view.clone();
        let view_close = view.clone();
        dialog
            .footer(footer)
            .on_ok(move |_, window, cx| view_commit.update(cx, |view, cx| view.apply(window, cx)))
            .on_close(move |_, window, cx| {
                view_close.update(cx, |view, _| {
                    view.stop.store(true, Ordering::Relaxed);
                });
                return_focus.focus(window, cx);
            })
    });
}

/// The credentials of a saved source, its secret read from the keychain on
/// this (background) thread.
fn resolve_login(
    secrets: &SharedSecretStore,
    login: &SourceLogin,
) -> Result<Credentials, SharedString> {
    let saved = match secrets.get(&login.secret) {
        Ok(saved) => saved.filter(|secret| !secret.is_empty()),
        Err(error) => return Err(secret_error(&error)),
    };
    let secret = saved.ok_or_else(|| t!("jumpserver.sync.no_secret"))?;
    let auth = match &login.auth {
        LoginKind::Password(username) => Auth::Password {
            username: username.clone(),
            password: secret,
        },
        LoginKind::AccessKey(id) => Auth::AccessKey {
            id: id.clone(),
            secret,
        },
    };
    Ok(Credentials {
        base_url: login.base_url.clone(),
        org: None,
        auth,
    })
}

/// Read one organization's tree and every asset detail, on a background
/// worker.
async fn fetch_org(
    fetcher: Arc<dyn JumpServerFetch>,
    credentials: Credentials,
    org: Option<OrgChoice>,
    stop: Arc<AtomicBool>,
) -> OrgData {
    let mut data = OrgData {
        org: org.clone(),
        nodes: HashMap::new(),
        assets: Vec::new(),
        details: HashMap::new(),
        failed: false,
    };
    if stop.load(Ordering::Relaxed) {
        data.failed = true;
        return data;
    }
    let (sender, receiver) = async_channel::unbounded::<Reading>();
    let mut credentials = credentials;
    credentials.org = org.as_ref().map(|org| org.id.clone());
    let read = Read {
        credentials,
        defer: Vec::new(),
        stop,
    };
    let outcome = fetcher.fetch(read, sender).await;
    while let Ok(reading) = receiver.try_recv() {
        match reading {
            Reading::Tree { fetched, .. } => {
                data.nodes = fetched
                    .nodes
                    .into_iter()
                    .map(|node| (node.id, node.path))
                    .collect();
                data.assets = fetched.assets;
            }
            Reading::Detail { id, detail, .. } => {
                data.details.insert(id, detail.map_err(|_| ()));
            }
            Reading::Failed { .. } => data.failed = true,
            Reading::Requests(_) => {}
        }
    }
    if outcome.is_err() {
        data.failed = true;
    }
    data
}

/// What syncing `source` would change, against the hosts already entered
/// through it.
fn plan_sync(
    store: &HostStore,
    source: JumpServerServerId,
    source_name: SharedString,
    orgs: &[OrgChoice],
    data: &[OrgData],
) -> SyncPlan {
    let mut plan = SyncPlan {
        source_name,
        added: Vec::new(),
        updated: Vec::new(),
        removed: Vec::new(),
        unread: 0,
    };
    let multi_org = orgs.len() > 1;
    let mut by_org: HashMap<Option<String>, &OrgData> = HashMap::new();
    for org_data in data {
        by_org.insert(org_data.org.as_ref().map(|org| org.id.clone()), org_data);
    }
    // The hosts already entered through this source, by organization and
    // asset.
    let mut existing: HashMap<(Option<String>, String), Vec<&Host>> = HashMap::new();
    for host in store.hosts() {
        let Route::JumpServer(jump) = &host.route else {
            continue;
        };
        if jump.server != source {
            continue;
        }
        let org_key = jump.org.as_deref().map(str::to_string);
        match by_org.get(&org_key) {
            Some(org_data) if org_data.failed => {
                // The organization could not be read: leave its hosts.
                plan.unread += 1;
            }
            Some(_) => {
                existing
                    .entry((org_key, jump.asset.to_string()))
                    .or_default()
                    .push(host);
            }
            None => {
                if orgs.is_empty() || org_key.is_none() {
                    // The bastion named no organizations, or the host names
                    // none: there is nothing to compare it against.
                    plan.unread += 1;
                } else {
                    // An organization the account no longer sees.
                    plan.removed.push(RemovedHost {
                        id: host.id,
                        name: host.name.clone(),
                    });
                }
            }
        }
    }
    for org_data in data {
        if org_data.failed {
            continue;
        }
        let org = org_data.org.as_ref();
        let org_key = org.map(|org| org.id.clone());
        for asset in &org_data.assets {
            let key = (org_key.clone(), asset.asset_id.clone());
            let hosts = existing.remove(&key).unwrap_or_default();
            let detail = match org_data.details.get(&asset.asset_id) {
                Some(Ok(detail)) => detail,
                // The detail was not read: its hosts are left as they are.
                _ => {
                    plan.unread += hosts.len();
                    continue;
                }
            };
            if !detail.is_active || detail.ssh_port.is_none() {
                for host in hosts {
                    plan.removed.push(RemovedHost {
                        id: host.id,
                        name: host.name.clone(),
                    });
                }
                continue;
            }
            let accounts = &detail.accounts;
            let mut kept = false;
            for host in hosts {
                let Route::JumpServer(jump) = &host.route else {
                    continue;
                };
                let stored: &str = jump.account.as_ref();
                let account = accounts.iter().find(|account| {
                    account.alias.as_str() == stored || account.id.as_str() == stored
                });
                match account {
                    Some(account) => {
                        kept = true;
                        if let Some(update) = update_for_host(host, jump, detail, account) {
                            plan.updated.push(update);
                        }
                    }
                    None => plan.removed.push(RemovedHost {
                        id: host.id,
                        name: host.name.clone(),
                    }),
                }
            }
            // A new asset, or one whose saved accounts all went: one host
            // with its first account, as the import wizard picks them. The
            // host takes the asset's name, as the web asset tree shows it,
            // without the account suffix the wizard uses to tell rows apart.
            if !kept && let Some(account) = accounts.first() {
                let name = detail.name.trim().to_string();
                let group = group_path(org, detail, &org_data.nodes, multi_org);
                let draft = new_host_draft(detail, account, org, source, &name);
                let os = detail.platform.as_deref().and_then(host_os_of_platform);
                plan.added.push(NewHost {
                    name: name.into(),
                    draft,
                    group,
                    os,
                });
            }
        }
    }
    // New hosts go in the order JumpServer's web asset tree shows them:
    // groups by path and hosts inside a group by asset name (then address),
    // case-insensitively with numeric runs compared by value.
    plan.added.sort_by(|a, b| {
        web_compare(&a.group, &b.group)
            .then_with(|| web_compare(a.draft.name.as_ref(), b.draft.name.as_ref()))
            .then_with(|| web_compare(a.draft.address.as_ref(), b.draft.address.as_ref()))
    });
    // Hosts of assets the tree no longer lists are gone from the bastion.
    for (_, hosts) in existing {
        for host in hosts {
            plan.removed.push(RemovedHost {
                id: host.id,
                name: host.name.clone(),
            });
        }
    }
    plan
}

/// The host's changes against what the bastion now names, or `None` when
/// it is the same. Its name, group and notes are the user's and stay.
fn update_for_host(
    host: &Host,
    jump: &JumpServerRoute,
    asset: &AssetRow,
    account: &AccountRow,
) -> Option<UpdatedHost> {
    let mut draft = host.draft();
    let mut changed = false;
    if draft.address.as_ref() != asset.address.as_str() {
        draft.address = asset.address.clone().into();
        changed = true;
    }
    let port = asset.ssh_port.unwrap_or(22);
    if draft.port != port {
        draft.port = port;
        changed = true;
    }
    let user = account.username.trim();
    if draft.user.as_ref() != user {
        draft.user = user.to_string().into();
        changed = true;
    }
    if jump.account.as_ref() != account.alias.as_str() {
        let mut route = jump.clone();
        route.account = account.alias.clone().into();
        draft.route = Route::JumpServer(route);
        changed = true;
    }
    let desired_os = asset.platform.as_deref().and_then(host_os_of_platform);
    let os = match desired_os {
        Some(desired) if !os_satisfies(host.os, desired) => {
            changed = true;
            Some(desired)
        }
        _ => None,
    };
    changed.then(|| UpdatedHost {
        id: host.id,
        name: host.name.clone(),
        draft,
        os,
    })
}

/// Whether a host already marked `current` matches what the bastion's
/// platform names. A plain Linux platform covers every distribution, so a
/// more exact mark the system probe found after connecting (Ubuntu, Alpine,
/// …) is kept instead of being reported as a change back to Linux.
fn os_satisfies(current: Option<HostOs>, desired: HostOs) -> bool {
    match current {
        Some(current) => current == desired || (desired == HostOs::Linux && current.is_linux()),
        None => false,
    }
}

/// Compare two labels the way JumpServer's web asset tree does (a browser
/// `Intl.Collator` with `numeric: true` and `sensitivity: 'base'`):
/// case-insensitively, with runs of digits compared by value, so `server-2`
/// comes before `server-10` and `alpha` before `Beta`.
fn web_compare(a: &str, b: &str) -> CmpOrdering {
    fn digit_run_end(chars: &[char], start: usize) -> usize {
        let mut end = start;
        while end < chars.len() && chars[end].is_ascii_digit() {
            end += 1;
        }
        end
    }
    fn number_order(a: &[char], b: &[char]) -> CmpOrdering {
        let trimmed = |digits: &[char]| match digits.iter().position(|digit| *digit != '0') {
            Some(first) => digits[first..].to_vec(),
            None => Vec::new(),
        };
        let (a, b) = (trimmed(a), trimmed(b));
        a.len().cmp(&b.len()).then_with(|| a.cmp(&b))
    }
    let (a, b): (Vec<char>, Vec<char>) = (
        a.to_lowercase().chars().collect(),
        b.to_lowercase().chars().collect(),
    );
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let (a_end, b_end) = (digit_run_end(&a, i), digit_run_end(&b, j));
            let order = number_order(&a[i..a_end], &b[j..b_end]);
            if order != CmpOrdering::Equal {
                return order;
            }
            i = a_end;
            j = b_end;
        } else {
            let order = a[i].cmp(&b[j]);
            if order != CmpOrdering::Equal {
                return order;
            }
            i += 1;
            j += 1;
        }
    }
    (i < a.len()).cmp(&(j < b.len()))
}

/// The group path an asset's new host is placed in: the tree's path, with
/// the organization's name in front when several organizations are read at
/// once (as the import wizard does).
fn group_path(
    org: Option<&OrgChoice>,
    asset: &AssetRow,
    nodes: &HashMap<String, String>,
    multi_org: bool,
) -> String {
    let path = asset
        .nodes
        .first()
        .and_then(|node| nodes.get(node))
        .cloned()
        .unwrap_or_default();
    match (org, multi_org) {
        (Some(org), true) if path.is_empty() => org.name.clone(),
        (Some(org), true) => format!("{}/{}", org.name, path),
        _ => path,
    }
}

/// A new host entered through `server`, in `org`, with `account`.
fn new_host_draft(
    asset: &AssetRow,
    account: &AccountRow,
    org: Option<&OrgChoice>,
    server: JumpServerServerId,
    name: &str,
) -> HostDraft {
    let mut route = JumpServerRoute::new(server, asset.asset_id.clone(), account.alias.clone());
    if let Some(org) = org {
        route = route.with_org(org.id.clone());
    }
    let mut draft = HostDraft::new(
        name.trim().to_string(),
        asset.address.clone(),
        asset.ssh_port.unwrap_or(22),
        account.username.trim().to_string(),
        AuthKind::NoPassword,
        None,
    )
    .with_route(Route::JumpServer(route));
    draft.shell_only = true;
    draft
}

#[cfg(test)]
mod tests {
    use super::web_compare;

    #[test]
    fn web_order_is_case_insensitive_and_numeric() {
        let mut names = ["server-10", "Beta", "server-2", "alpha", "server-1"];
        names.sort_by(|a, b| web_compare(a, b));
        assert_eq!(
            names,
            ["alpha", "Beta", "server-1", "server-2", "server-10"]
        );
    }
}
