//! The JumpServer import wizard: the bastion and how to call its API, the
//! organization when the account has several, then the assets it may
//! connect to, one row each, to pick, name and group before they are
//! added. The rows are hosts entered through the bastion (route
//! `jumpserver`): the connection mints a connection token there, and the
//! assets' own logins are never read.

use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IndexPath, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    dialog::{DialogAction, DialogClose, DialogFooter},
    form::{Field, Form},
    h_flex,
    input::{Input, InputContentType, InputEvent, InputState},
    scroll::ScrollableElement as _,
    select::{Select, SelectEvent, SelectState},
    spinner::Spinner,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellrs_jumpserver::Trace;
use zeroize::Zeroizing;

use crate::host::{
    AuthKind, ErrorMessage as _, HostDraft, HostOs, HostStore, JumpServerAuth, JumpServerRoute,
    JumpServerServerDraft, JumpServerServerId, Route, host_os_of_platform, secret_error,
};
use crate::i18n::{UiLocale, t, tn};
use crate::shared::{dismiss_form_error, form_error_notification};

use super::describe::FetchError;
use super::fetch::{
    AccountRow, AssetRow, Auth, Credentials, Fetched, JumpServerFetch, OrgChoice, Read, Reading,
};

/// What an import added, for the workspace to count and report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportOutcome {
    pub hosts: usize,
    /// Whether some of it did not reach the database: that is reported on
    /// its own, so the import does not also claim success.
    pub failed: bool,
}

/// What runs once an import has been written.
pub type ImportHandler = Rc<dyn Fn(ImportOutcome, &mut Window, &mut App)>;

/// Every row is this tall: `uniform_list` measures the first and lays the
/// rest out alike, so rows without inputs must not be shorter.
const ROW_HEIGHT: f32 = 2.75;

/// How many requests the table keeps to show: what a read was doing
/// lately, not its whole history.
const REQUESTS_KEPT: usize = 12;

/// How many organizations are read at once. Each occupies a background
/// worker for its bastion, so a whole list of organizations does not take
/// the executor for itself.
const ORGS_AT_ONCE: usize = 3;

/// One asset of the tree, and what has been read of it.
struct Entry {
    asset: AssetRow,
    /// The organization the asset was read in, `None` for the session's
    /// own. Every host of the entry is entered through this organization's
    /// source.
    org: Option<OrgChoice>,
    /// The group path the tree put it under.
    group: String,
    /// The checkbox while its accounts are not read yet: whether the asset
    /// is to be imported, its first account picked once they are.
    want: bool,
    /// How the reading of its accounts stands.
    read: Detail,
    /// One for each account it may be entered by; empty until they are read.
    lines: Vec<Line>,
}

/// How the reading of one asset's accounts stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Detail {
    /// Still being read: the row shows the asset and says so.
    Pending,
    /// It could not be read: the row says so, and imports nothing.
    Failed,
    Done,
}

/// One account of an asset whose detail was read: one row, and the host
/// the import makes of it.
struct Line {
    account: AccountRow,
    selected: bool,
    /// A host of this source at this asset and account is already saved.
    existing: bool,
    /// The name and the group as they stand, typed or not.
    name: String,
    group: String,
    /// Made the first time the line is drawn: a bastion can name thousands
    /// of assets, and each input holds window listeners of its own.
    editors: Option<RowEditors>,
}

struct RowEditors {
    name: Entity<InputState>,
    group: Entity<InputState>,
    _subscriptions: [Subscription; 2],
}

/// Where a row of the table is: the asset, and which of its accounts
/// (`None` for an asset whose accounts are not read, or could not be).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    entry: usize,
    line: Option<usize>,
}

/// Which step of the wizard the dialog shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// The bastion and its login.
    Form,
    /// The organization, when the account has several.
    Orgs,
    /// The assets and accounts, checked and named.
    Preview,
}

/// Where reading the bastion stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Working {
    Orgs,
    Assets,
}

pub struct JumpServerDialog {
    store: Entity<HostStore>,
    fetcher: Arc<dyn JumpServerFetch>,
    step: Step,
    working: Option<Working>,
    /// When the read of the assets began, to say how long it has taken.
    started: Option<Instant>,
    /// What went wrong, said under the form.
    error: Option<SharedString>,
    /// The saved sources, by id, as the 源 field offers them; the new one
    /// stands at its top.
    sources: Vec<JumpServerServerId>,
    source: Entity<SelectState<Vec<SharedString>>>,
    /// The saved source the form shows, when one is picked.
    chosen: Option<JumpServerServerId>,
    url: Entity<InputState>,
    auth: Entity<SelectState<Vec<SharedString>>>,
    /// `true` for a password, `false` for an AccessKey.
    password_auth: bool,
    user: Entity<InputState>,
    secret: Entity<InputState>,
    /// Whether the secret field's placeholder said a saved secret answers.
    secret_hint_saved: bool,
    /// The secret the login answered with, whichever field it came from:
    /// every source the import writes gets it, so each organization can
    /// mint its own tokens. This is what the form may have cleared after
    /// the login — a picked source's secret is read from the keychain and
    /// kept here until the dialog closes.
    login_secret: Option<Zeroizing<String>>,
    /// The organizations the account belongs to, as the org step offers
    /// them, and which are ticked to be read. Empty when the bastion named
    /// none: the session's own organization is read.
    orgs: Vec<OrgChoice>,
    org_selected: Vec<bool>,
    /// Whether the read under way covers more than one organization: group
    /// paths then start with the organization's name, so two organizations
    /// that spell a group alike stay apart.
    multi_org: bool,
    /// Every asset the trees named, in the order the table shows them; a
    /// row is one account of one of them.
    entries: Vec<Entry>,
    /// What each row of the table is, from `entries`.
    rows: Vec<Place>,
    /// The assets and accounts this source has hosts of already, as the
    /// read began, by organization.
    saved: HashSet<(Option<String>, String, String)>,
    /// Assets whose detail named no SSH protocol (a database, an RDP
    /// host): not listed, and counted at the end.
    unusable: usize,
    /// Assets the bastion has disabled: they cannot be entered, so they
    /// are not listed either, and counted at the end.
    disabled: usize,
    /// The organizations whose tree came, by id (`None` for the session's
    /// own): only there can an imported host be told gone.
    tree_orgs: HashSet<Option<String>>,
    /// Why an organization could not be read at all, in the words of the
    /// interface: shown above the table, or under the form when not one
    /// organization was read.
    org_errors: Vec<SharedString>,
    /// How many organizations' trees were read: the form comes back only
    /// when not a single one was.
    orgs_read: usize,
    /// The requests the read made lately, the last few, and whether the
    /// table says them: what a slow or failed read was doing.
    requests: VecDeque<Trace>,
    show_requests: bool,
    scroll: UniformListScrollHandle,
    _reads: Vec<Task<()>>,
    /// Set when the dialog is dropped: the read stops between two assets,
    /// and no background worker stays on it for a bastion that is slow.
    stop: Arc<AtomicBool>,
    _locale: Subscription,
    _choices: [Subscription; 3],
}

impl JumpServerDialog {
    fn new(
        store: Entity<HostStore>,
        fetcher: Arc<dyn JumpServerFetch>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let locale = cx.observe_global_in::<UiLocale>(window, |this, window, cx| {
            this.refresh_labels(window, cx);
        });
        let sources = store
            .read(cx)
            .jumpserver_servers()
            .iter()
            .map(|server| server.id)
            .collect();
        let source = cx.new(|cx| SelectState::new(Vec::<SharedString>::new(), None, window, cx));
        let auth = cx.new(|cx| SelectState::new(Vec::<SharedString>::new(), None, window, cx));
        // The 源 picked: its fields fill the form. The 认证方式 changed:
        // the fields under it follow.
        let source_choice = cx.subscribe_in(
            &source,
            window,
            |this, _, event: &SelectEvent<Vec<SharedString>>, window, cx| {
                if let SelectEvent::Confirm(Some(_)) = event {
                    let ix = this.source.read(cx).selected_index(cx).map(|ix| ix.row);
                    if let Some(ix) = ix {
                        this.chose_source(ix, window, cx);
                    }
                }
            },
        );
        let auth_choice = cx.subscribe_in(
            &auth,
            window,
            |this, _, event: &SelectEvent<Vec<SharedString>>, window, cx| {
                if let SelectEvent::Confirm(Some(_)) = event {
                    let password = this
                        .auth
                        .read(cx)
                        .selected_index(cx)
                        .map(|ix| ix.row)
                        .unwrap_or(0)
                        == 0;
                    if password != this.password_auth {
                        this.password_auth = password;
                        this.sync_secret_hint(window, cx);
                    }
                }
            },
        );
        let user = cx.new(|cx| InputState::new(window, cx));
        let user_change =
            cx.subscribe_in(&user, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.sync_secret_hint(window, cx);
                }
            });
        let mut this = Self {
            store,
            fetcher,
            step: Step::Form,
            working: None,
            started: None,
            error: None,
            sources,
            source,
            chosen: None,
            url: cx.new(|cx| InputState::new(window, cx).placeholder("https://jms.example.com")),
            auth,
            password_auth: true,
            user,
            secret: cx.new(|cx| InputState::new(window, cx)),
            secret_hint_saved: false,
            login_secret: None,
            orgs: Vec::new(),
            org_selected: Vec::new(),
            multi_org: false,
            entries: Vec::new(),
            rows: Vec::new(),
            saved: HashSet::new(),
            unusable: 0,
            disabled: 0,
            tree_orgs: HashSet::new(),
            org_errors: Vec::new(),
            orgs_read: 0,
            requests: VecDeque::new(),
            show_requests: false,
            scroll: UniformListScrollHandle::new(),
            _reads: Vec::new(),
            stop: Arc::new(AtomicBool::new(false)),
            _locale: locale,
            _choices: [source_choice, auth_choice, user_change],
        };
        this.refresh_labels(window, cx);
        this
    }

    /// The 源 and 认证方式 fields' choices, in the language of now.
    fn refresh_labels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut source_labels = vec![t!("jumpserver.form.source_new")];
        {
            let store = self.store.read(cx);
            for id in &self.sources {
                let Some(server) = store.jumpserver_server(*id) else {
                    continue;
                };
                source_labels.push(server.name.clone());
            }
        }
        let selected = self
            .chosen
            .and_then(|id| self.sources.iter().position(|source| *source == id))
            .map(|ix| IndexPath::new(ix + 1));
        self.source.update(cx, |select, cx| {
            select.set_items(source_labels, window, cx);
            select.set_selected_index(selected, window, cx);
        });
        let auth_labels = vec![
            t!("jumpserver.form.auth_password"),
            t!("jumpserver.form.auth_key"),
        ];
        let chosen = (self.password_auth as usize).min(1);
        self.auth.update(cx, |select, cx| {
            select.set_items(auth_labels, window, cx);
            select.set_selected_index(Some(IndexPath::new(chosen)), window, cx);
        });
        cx.notify();
    }

    /// Fill the form from a saved source picked in the 源 field: its
    /// address, its kind of login, and its user or key id. The secret
    /// stays empty: what is saved answers, unless something is typed.
    fn chose_source(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.chosen = ix
            .checked_sub(1)
            .and_then(|ix| self.sources.get(ix).copied());
        let Some(server) = self
            .chosen
            .and_then(|id| self.store.read(cx).jumpserver_server(id))
            .cloned()
        else {
            // 新建连接: no saved secret answers now.
            self.sync_secret_hint(window, cx);
            cx.notify();
            return;
        };
        self.url.update(cx, |input, cx| {
            input.set_value(server.base_url.as_ref(), window, cx)
        });
        match &server.auth {
            JumpServerAuth::Password { username } => {
                self.password_auth = true;
                self.user.update(cx, |input, cx| {
                    input.set_value(username.as_ref(), window, cx)
                });
            }
            JumpServerAuth::AccessKey { id } => {
                self.password_auth = false;
                self.user
                    .update(cx, |input, cx| input.set_value(id.as_ref(), window, cx));
            }
        }
        self.secret
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.refresh_labels(window, cx);
        self.sync_secret_hint(window, cx);
        cx.notify();
    }

    /// Whether the secret field may stay empty: a saved source is picked
    /// and the form still names that source's login. Changing the kind of
    /// login or the user asks for the secret again.
    fn saved_secret_in_use(&self, cx: &App) -> bool {
        self.chosen.is_some_and(|id| {
            self.store
                .read(cx)
                .jumpserver_server(id)
                .is_some_and(|server| server.auth == form_auth(self, cx))
        })
    }

    /// Keep the secret field's placeholder in step with the form: a picked
    /// source's saved secret answers while the login is its own; another
    /// login has to be typed.
    fn sync_secret_hint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let saved = self.saved_secret_in_use(cx);
        if saved == self.secret_hint_saved {
            return;
        }
        self.secret_hint_saved = saved;
        let placeholder: SharedString = if saved {
            t!("jumpserver.form.secret_saved")
        } else {
            SharedString::default()
        };
        self.secret.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx)
        });
        cx.notify();
    }

    /// What the form says on this thread: values only, nothing that
    /// blocks. The keychain, when a saved source answers with its saved
    /// secret, is read on the background thread by [`resolve_credentials`].
    fn form_snapshot(&self, cx: &App) -> FormSnapshot {
        let saved = self
            .saved_secret_in_use(cx)
            .then(|| {
                self.chosen
                    .and_then(|id| self.store.read(cx).jumpserver_server(id))
                    .map(|server| server.secret())
            })
            .flatten();
        FormSnapshot {
            base_url: self.url.read(cx).value().trim().to_string(),
            password_auth: self.password_auth,
            user: self.user.read(cx).value().trim().to_string(),
            typed: self.secret.read(cx).value().to_string(),
            saved,
            secrets: self.store.read(cx).secrets(),
        }
    }

    /// The organizations ticked at the org step, in the order the bastion
    /// named them. Empty `orgs` (the bastion named none) reads the
    /// session's own: one `None`.
    fn selected_orgs(&self) -> Vec<Option<OrgChoice>> {
        if self.orgs.is_empty() {
            return vec![None];
        }
        self.orgs
            .iter()
            .zip(&self.org_selected)
            .filter(|(_, selected)| **selected)
            .map(|(org, _)| Some(org.clone()))
            .collect()
    }

    /// Connect: verify the credentials and list the organizations. One
    /// organization goes straight to reading it; several ask which, and
    /// any number of them may be ticked.
    fn connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let snapshot = self.form_snapshot(cx);
        self.error = None;
        self.working = Some(Working::Orgs);
        let fetcher = self.fetcher.clone();
        self._reads.push(cx.spawn_in(window, async move |this, cx| {
            let outcome = cx
                .background_spawn(async move {
                    let credentials = resolve_credentials(snapshot)?;
                    let secret = credentials.secret();
                    Ok::<_, SharedString>(
                        fetcher.orgs(credentials).await.map(|orgs| (orgs, secret)),
                    )
                })
                .await;
            this.update_in(cx, |this, window, cx| match outcome {
                Err(message) => {
                    this.working = None;
                    this.error = Some(message);
                    cx.notify();
                }
                Ok(orgs) => this.got_orgs(orgs, window, cx),
            })
            .ok();
        }));
        cx.notify();
    }

    fn got_orgs(
        &mut self,
        orgs: Result<(Vec<OrgChoice>, Zeroizing<String>), FetchError>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.working = None;
        match orgs {
            Err(error) => self.error = Some(error.message()),
            Ok((orgs, secret)) => {
                self.login_secret = Some(secret);
                self.orgs = orgs;
                // The org step starts on the first organization; the others
                // are a click away.
                self.org_selected = vec![false; self.orgs.len()];
                if let Some(first) = self.org_selected.first_mut() {
                    *first = true;
                }
                if self.orgs.is_empty() {
                    // The bastion named no organization this account can
                    // see: the session's own serves, read on.
                    self.read_assets(cx);
                } else if self.orgs.len() == 1 {
                    // One serves: asking is pointless, and naming it makes
                    // the requests land in it rather than in whatever
                    // organization the session defaults to.
                    self.read_assets(cx);
                } else {
                    self.step = Step::Orgs;
                }
            }
        }
        cx.notify();
    }

    /// Read the assets of the ticked organizations. Each tree comes first
    /// and is shown at once; each asset's accounts follow, one row each,
    /// and what has come can be imported while the rest is being read. The
    /// organizations are read a few at a time, each on a worker of its own.
    fn read_assets(&mut self, cx: &mut Context<Self>) {
        let orgs = self.selected_orgs();
        if orgs.is_empty() {
            self.error = Some(t!("jumpserver.org.none"));
            self.step = Step::Orgs;
            cx.notify();
            return;
        }
        let snapshot = self.form_snapshot(cx);
        self.multi_org = orgs.len() > 1;
        // A source this bastion already has gets the secret that just
        // logged in, before anything is read: reading an organization again
        // is also how a source imported before its secret was kept is
        // repaired, with no row left to import.
        self.remember_secrets(cx);
        // What each organization's source has hosts of already: computed
        // now, from the sources as they stand before this import.
        self.saved.clear();
        let mut deferred: HashMap<Option<String>, Vec<String>> = HashMap::new();
        for org in &orgs {
            let org_id = org.as_ref().map(|org| org.id.clone());
            let saved = self.saved_accounts(org.as_ref(), cx);
            let assets: HashSet<String> = saved.iter().map(|(asset, _)| asset.clone()).collect();
            deferred.insert(org_id.clone(), assets.into_iter().collect());
            self.saved.extend(
                saved
                    .into_iter()
                    .map(|(asset, account)| (org_id.clone(), asset, account)),
            );
        }
        self.step = Step::Preview;
        self.working = Some(Working::Assets);
        self.started = Some(Instant::now());
        self.error = None;
        self.entries.clear();
        self.rows.clear();
        self.unusable = 0;
        self.disabled = 0;
        self.tree_orgs.clear();
        self.org_errors.clear();
        self.orgs_read = 0;
        self.requests.clear();
        self.stop = Arc::new(AtomicBool::new(false));
        let fetcher = self.fetcher.clone();
        let stop = self.stop.clone();
        let permits = Arc::new(tokio::sync::Semaphore::new(ORGS_AT_ONCE));
        let (progress, lines) = async_channel::unbounded::<Reading>();
        // Each thing a fetch tells lands in the dialog as it lands; the
        // channel closes when the last fetch ends, and the read is over.
        self._reads.push(cx.spawn(async move |this, cx| {
            while let Ok(reading) = lines.recv().await {
                this.update(cx, |this, cx| this.got(reading, cx)).ok();
            }
            this.update(cx, |this, cx| this.finished(cx)).ok();
        }));
        for org in orgs {
            let snapshot = snapshot.clone();
            let fetcher = fetcher.clone();
            let stop = stop.clone();
            let progress = progress.clone();
            let permits = permits.clone();
            let org_id = org.as_ref().map(|org| org.id.clone());
            let deferred = deferred.get(&org_id).cloned().unwrap_or_default();
            self._reads.push(cx.spawn(async move |_this, cx| {
                // A few organizations are read at once: each blocks a
                // background worker on its bastion, and a whole list of
                // them must not take the executor for itself.
                let permit = permits.acquire_owned().await.ok();
                let sender = progress.clone();
                let fetch_org = org_id.clone();
                let outcome = cx
                    .background_spawn(async move {
                        let mut credentials = resolve_credentials(snapshot)?;
                        credentials.org = fetch_org;
                        let read = Read {
                            credentials,
                            defer: deferred,
                            stop,
                        };
                        Ok::<_, SharedString>(fetcher.fetch(read, sender).await)
                    })
                    .await;
                drop(permit);
                if let Err(message) = outcome {
                    // The form's own reason, when it was the form that
                    // stopped the read (no secret, no address), or the
                    // read's: the organization's row is not read.
                    let error = FetchError::Unreachable {
                        message: message.to_string(),
                    };
                    let _ = progress.send(Reading::Failed { org: org_id, error }).await;
                }
            }));
        }
        // The elapsed time in the status line moves while the read is on.
        self._reads.push(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                let reading = this
                    .update(cx, |this, cx| {
                        let reading = this.working == Some(Working::Assets);
                        if reading {
                            cx.notify();
                        }
                        reading
                    })
                    .unwrap_or(false);
                if !reading {
                    break;
                }
            }
        }));
        cx.notify();
    }

    /// The assets and accounts one organization has hosts of already, as
    /// `(asset, account)` with the account by its alias and by its id: a
    /// host imported before the alias was known keeps the id.
    fn saved_accounts(&self, org: Option<&OrgChoice>, cx: &App) -> HashSet<(String, String)> {
        let store = self.store.read(cx);
        let org_id = org.map(|org| org.id.as_str());
        let draft = source_draft(self.url.read(cx).value().trim());
        let servers: HashSet<JumpServerServerId> = store
            .jumpserver_servers()
            .iter()
            .filter(|server| server.draft().is_same(&draft))
            .map(|server| server.id)
            .collect();
        if servers.is_empty() {
            return HashSet::new();
        }
        store
            .hosts()
            .iter()
            .filter_map(|host| match &host.route {
                Route::JumpServer(jump)
                    if servers.contains(&jump.server) && jump.org.as_deref() == org_id =>
                {
                    Some((jump.asset.to_string(), jump.account.to_string()))
                }
                _ => None,
            })
            .collect()
    }

    /// Write the secret that just logged in into the bastion's source if it
    /// already exists. A source imported before its secret was kept has the
    /// hosts but no way to mint tokens; reading an organization again
    /// repairs it, even when every row is 已导入.
    fn remember_secrets(&mut self, cx: &mut Context<Self>) {
        let Some(secret) = self.login_secret.clone() else {
            return;
        };
        let base_url = self.url.read(cx).value().trim().to_string();
        let auth = form_auth(self, cx);
        let draft = source_draft(&base_url);
        let target = {
            let store = self.store.read(cx);
            // Another account's source for the same bastion is not this
            // login's to rewrite.
            store
                .jumpserver_servers()
                .iter()
                .find(|saved| saved.draft().is_same(&draft) && saved.auth == auth)
                .map(|saved| saved.secret())
        };
        if let Some(target) = target {
            let value = secret.as_str().to_string();
            self.store
                .update(cx, |store, cx| store.save_secret(target, Some(value), cx));
        }
    }

    /// One thing the read told.
    fn got(&mut self, reading: Reading, cx: &mut Context<Self>) {
        match reading {
            Reading::Tree {
                org,
                fetched,
                requests,
            } => self.got_tree(org.as_deref(), fetched, requests),
            Reading::Detail {
                org,
                id,
                detail,
                requests,
            } => self.got_detail(org.as_deref(), &id, detail, requests),
            Reading::Requests(requests) => self.keep(requests),
            Reading::Failed { org, error } => self.org_failed(org.as_deref(), error),
        }
        cx.notify();
    }

    /// One organization could not be read at all: said with its name, so a
    /// multi-organization read says which one.
    fn org_failed(&mut self, org: Option<&str>, error: FetchError) {
        let message = match self.org_choice(org) {
            Some(org) => t!(
                "jumpserver.org.failed",
                name = org.name.as_str(),
                reason = error.message()
            ),
            None => error.message(),
        };
        if !self.org_errors.contains(&message) {
            self.org_errors.push(message);
        }
    }

    /// The organization with this id, as the org step named it.
    fn org_choice(&self, org: Option<&str>) -> Option<&OrgChoice> {
        let org = org?;
        self.orgs.iter().find(|choice| choice.id == org)
    }

    /// One organization's tree: every asset, shown at once, each waiting
    /// for its accounts. With more than one organization read, the group
    /// path starts with the organization's name, so two organizations that
    /// spell a group alike stay apart.
    fn got_tree(&mut self, org: Option<&str>, fetched: Fetched, requests: Vec<Trace>) {
        self.keep(requests);
        self.orgs_read += 1;
        self.tree_orgs.insert(org.map(str::to_string));
        let org = self.org_choice(org).cloned();
        let prefix = match (&org, self.multi_org) {
            (Some(org), true) => Some(org.name.clone()),
            _ => None,
        };
        let groups: HashMap<String, String> = fetched
            .nodes
            .iter()
            .map(|node| (node.id.clone(), node.path.clone()))
            .collect();
        let entries: Vec<Entry> = fetched
            .assets
            .into_iter()
            .filter_map(|asset| {
                // A newer server may say in the tree what only the detail
                // says on 3.10 and 5: a disabled asset is nothing to list.
                if !asset.is_active {
                    self.disabled += 1;
                    return None;
                }
                let path = asset
                    .nodes
                    .first()
                    .and_then(|node| groups.get(node))
                    .cloned()
                    .unwrap_or_default();
                let group = match prefix {
                    Some(ref org) if path.is_empty() => org.clone(),
                    Some(ref org) => format!("{org}/{path}"),
                    None => path,
                };
                Some(Entry {
                    asset,
                    org: org.clone(),
                    group,
                    want: true,
                    read: Detail::Pending,
                    lines: Vec::new(),
                })
            })
            .collect();
        // Every organization's tree adds to the one table, in group order,
        // then by name: the rows keep their order as the accounts come in
        // under them.
        self.entries.extend(entries);
        self.entries.sort_by(|left, right| {
            (&left.group, &left.asset.name, &left.asset.asset_id).cmp(&(
                &right.group,
                &right.asset.name,
                &right.asset.asset_id,
            ))
        });
        self.index_rows();
    }

    /// One asset's accounts: its row becomes one row for each of them. An
    /// asset the bastion has disabled, or one that serves no SSH protocol,
    /// is nothing to import, and is not listed.
    fn got_detail(
        &mut self,
        org: Option<&str>,
        id: &str,
        detail: Result<AssetRow, FetchError>,
        requests: Vec<Trace>,
    ) {
        self.keep(requests);
        let Some(ix) = self.entries.iter().position(|entry| {
            entry.asset.asset_id == id && entry.org.as_ref().map(|org| org.id.as_str()) == org
        }) else {
            return;
        };
        let (want, group, org_id) = {
            let entry = &self.entries[ix];
            (
                entry.want,
                entry.group.clone(),
                entry.org.as_ref().map(|org| org.id.clone()),
            )
        };
        match detail {
            Err(_) => self.entries[ix].read = Detail::Failed,
            Ok(asset) if !asset.is_active => {
                self.entries.remove(ix);
                self.disabled += 1;
            }
            Ok(asset) if asset.ssh_port.is_none() => {
                self.entries.remove(ix);
                self.unusable += 1;
            }
            Ok(asset) => {
                let several = asset.accounts.len() > 1;
                let lines = asset
                    .accounts
                    .iter()
                    .enumerate()
                    .map(|(ix, account)| {
                        // The first account is picked, as the checkbox on
                        // the waiting row stood; the rest are left to pick.
                        let existing = self.saved.contains(&(
                            org_id.clone(),
                            asset.asset_id.clone(),
                            account.alias.clone(),
                        )) || self.saved.contains(&(
                            org_id.clone(),
                            asset.asset_id.clone(),
                            account.id.clone(),
                        ));
                        Line {
                            selected: want && ix == 0 && !existing,
                            existing,
                            name: row_name(&asset, account, several),
                            group: group.clone(),
                            account: account.clone(),
                            editors: None,
                        }
                    })
                    .collect();
                let entry = &mut self.entries[ix];
                entry.lines = lines;
                entry.asset = asset;
                entry.read = Detail::Done;
            }
        }
        self.index_rows();
    }

    /// The requests the read made, the last few.
    fn keep(&mut self, requests: Vec<Trace>) {
        self.requests.extend(requests);
        while self.requests.len() > REQUESTS_KEPT {
            self.requests.pop_front();
        }
    }

    /// What each row of the table is: every account of an asset whose
    /// accounts were read, and one waiting or failed row for each other.
    fn index_rows(&mut self) {
        self.rows.clear();
        for (index, entry) in self.entries.iter().enumerate() {
            if entry.lines.is_empty() {
                self.rows.push(Place {
                    entry: index,
                    line: None,
                });
            } else {
                self.rows.extend((0..entry.lines.len()).map(|line| Place {
                    entry: index,
                    line: Some(line),
                }));
            }
        }
    }

    /// The read is over. A read where no organization's tree came is an
    /// error under the form; accounts that could not be read, and assets
    /// left out, are said above the table, which keeps what did come.
    fn finished(&mut self, cx: &mut Context<Self>) {
        self.working = None;
        self.started = None;
        let failed = self
            .entries
            .iter()
            .filter(|entry| entry.read == Detail::Failed)
            .count();
        if self.entries.is_empty()
            && self.unusable == 0
            && self.disabled == 0
            && self.orgs_read == 0
            && !self.org_errors.is_empty()
        {
            self.step = Step::Form;
            self.error = Some(SharedString::from(
                self.org_errors
                    .iter()
                    .map(|message| message.as_ref())
                    .collect::<Vec<_>>()
                    .join(" "),
            ));
            cx.notify();
            return;
        }
        let mut said: Vec<String> = self
            .org_errors
            .iter()
            .map(|message| message.to_string())
            .collect();
        if failed > 0 {
            said.push(t!("jumpserver.preview.partial", count = failed.to_string()).to_string());
        }
        if self.unusable > 0 {
            said.push(
                t!(
                    "jumpserver.preview.no_ssh",
                    count = self.unusable.to_string()
                )
                .to_string(),
            );
        }
        if self.disabled > 0 {
            said.push(
                t!(
                    "jumpserver.preview.disabled",
                    count = self.disabled.to_string()
                )
                .to_string(),
            );
        }
        let missing = self.missing_hosts(cx);
        if missing > 0 {
            said.push(t!("jumpserver.preview.missing", count = missing.to_string()).to_string());
        }
        self.error = (!said.is_empty()).then(|| SharedString::from(said.join(" ")));
        cx.notify();
    }

    /// How many hosts already imported through this bastion are no longer
    /// offered by it: their asset is gone or disabled, its account is gone,
    /// or their organization is one the account no longer sees. An asset
    /// whose accounts could not be read is not counted: the read failed,
    /// not the asset.
    fn missing_hosts(&self, cx: &App) -> usize {
        let store = self.store.read(cx);
        let draft = source_draft(self.url.read(cx).value().trim());
        let servers: HashSet<JumpServerServerId> = store
            .jumpserver_servers()
            .iter()
            .filter(|server| server.draft().is_same(&draft))
            .map(|server| server.id)
            .collect();
        if servers.is_empty() {
            return 0;
        }
        let missing_org = if self.orgs.is_empty() {
            0
        } else {
            let current: HashSet<&str> = self.orgs.iter().map(|org| org.id.as_str()).collect();
            store
                .hosts()
                .iter()
                .filter(|host| match &host.route {
                    Route::JumpServer(jump) if servers.contains(&jump.server) => jump
                        .org
                        .as_deref()
                        .is_some_and(|org| !current.contains(org)),
                    _ => false,
                })
                .count()
        };
        let mut missing_account = 0;
        for (org, asset, account) in &self.saved {
            if !self.tree_orgs.contains(org) {
                continue;
            }
            let entries: Vec<&Entry> = self
                .entries
                .iter()
                .filter(|entry| {
                    entry.org.as_ref().map(|org| &org.id) == org.as_ref()
                        && entry.asset.asset_id == *asset
                })
                .collect();
            if entries.is_empty() {
                // The tree does not list it: gone, disabled or no SSH.
                missing_account += 1;
                continue;
            }
            if !entries.iter().any(|entry| entry.read == Detail::Done) {
                continue;
            }
            let found = entries
                .iter()
                .filter(|entry| entry.read == Detail::Done)
                .any(|entry| {
                    entry.lines.iter().any(|line| {
                        line.account.alias.as_str() == account
                            || line.account.id.as_str() == account
                    })
                });
            if !found {
                missing_account += 1;
            }
        }
        missing_org + missing_account
    }

    /// Back to the organization step: an organization that held nothing is
    /// not the only one the account may have.
    fn pick_org(&mut self, cx: &mut Context<Self>) {
        self.working = None;
        self.error = None;
        self.step = Step::Orgs;
        cx.notify();
    }

    /// How many rows can be ticked: the accounts not imported already, and
    /// the assets still waiting for theirs.
    fn selectable(&self) -> usize {
        self.entries
            .iter()
            .map(|entry| match entry.read {
                Detail::Pending => 1,
                _ => entry.lines.iter().filter(|line| !line.existing).count(),
            })
            .sum()
    }

    /// How far the accounts have come: the assets read, and all there are.
    fn accounted(&self) -> (usize, usize) {
        let done = self
            .entries
            .iter()
            .filter(|entry| entry.read != Detail::Pending)
            .count()
            + self.unusable
            + self.disabled;
        (done, self.entries.len() + self.unusable + self.disabled)
    }

    /// How many hosts the commit button would import.
    fn import_count(&self) -> usize {
        self.importing().len()
    }

    /// The lines the import would write, with the assets they belong to.
    fn importing(&self) -> Vec<(&Entry, &Line)> {
        self.entries
            .iter()
            .flat_map(|entry| {
                entry
                    .lines
                    .iter()
                    .filter(|line| line.will_import())
                    .map(move |line| (entry, line))
            })
            .collect()
    }

    fn set_all_selected(&mut self, selected: bool, cx: &mut Context<Self>) {
        for entry in &mut self.entries {
            entry.want = selected;
            for line in &mut entry.lines {
                if !line.existing {
                    line.selected = selected;
                }
            }
        }
        cx.notify();
    }

    /// The checkbox of a row: an asset's while its accounts are not read,
    /// one account's after.
    fn set_selected(
        &mut self,
        asset: &str,
        line: Option<usize>,
        selected: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.asset.asset_id == asset)
        {
            match line {
                Some(line) => {
                    if let Some(line) = entry.lines.get_mut(line)
                        && !line.existing
                    {
                        line.selected = selected;
                    }
                }
                None if entry.read == Detail::Pending => entry.want = selected,
                None => {}
            }
        }
        cx.notify();
    }

    /// Find a line by what it is — its asset, and which account of it —
    /// and change it. Rows take their places as the accounts come in, so
    /// where a line stands is not what it is.
    fn change_line(
        &mut self,
        asset: &str,
        line: usize,
        change: impl FnOnce(&mut Line),
    ) -> Option<usize> {
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.asset.asset_id == asset)?;
        if let Some(line) = entry.lines.get_mut(line) {
            change(line);
        }
        let entry = self
            .entries
            .iter()
            .position(|entry| entry.asset.asset_id == asset)?;
        self.rows
            .iter()
            .position(|place| place.entry == entry && place.line == Some(line))
    }

    /// Check the rows and write them: the source, its secret, then every
    /// host in one transaction. `false` keeps the dialog open.
    fn commit(
        &mut self,
        on_imported: &ImportHandler,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // Rows are imported from the preview only: the form's and the org
        // step's primary buttons answer Confirm too (they share the footer
        // with 取消), and a stray one must not write anything.
        if self.step != Step::Preview || self.import_count() == 0 {
            return false;
        }
        let base_url = self.url.read(cx).value().trim().to_string();
        if base_url.is_empty() {
            self.error = Some(t!("jumpserver.form.no_url"));
            cx.notify();
            return false;
        }
        let typed = self.secret.read(cx).value().to_string();
        let typed = (!typed.is_empty()).then_some(typed);
        let rows = self.importing();
        // The drafts, checked before anything is written: a row whose
        // group cannot be made or whose draft is broken says so and stops
        // the import, as an import of files does. The source they are
        // entered through is named after that check: it comes second, so
        // nothing is left behind when a row does not pass.
        for (entry, line) in &rows {
            if let Err(error) = self.store.read(cx).resolve_group_path(&line.group) {
                use crate::host::GroupPathError;
                let message = match error {
                    GroupPathError::EmptyLevel { path } => t!(
                        "host.import.error.group_empty_level",
                        name = line.name.as_str(),
                        path = path
                    ),
                    GroupPathError::Ambiguous { count, path } => t!(
                        "host.import.error.group_ambiguous",
                        name = line.name.as_str(),
                        count = count,
                        path = path
                    ),
                };
                window.push_notification(form_error_notification(message), cx);
                return false;
            }
            if let Err(error) = host_draft(entry, line, JumpServerServerId(0)).0.validated() {
                window.push_notification(form_error_notification(error.message()), cx);
                return false;
            }
        }
        // One source serves every organization the rows come from: the
        // picked one, a saved one of this bastion and login, or a new one.
        // Each host carries its own organization.
        let server = self.source_for_bastion(&base_url, cx);
        // The secret the login answered with goes into that source. The
        // typed field answers while the login kept it; a saved source whose
        // secret answered already holds it.
        let secret = self
            .login_secret
            .clone()
            .or_else(|| typed.clone().map(Zeroizing::new));
        if let Some(secret) = secret
            && let Some(secret_ref) = self
                .store
                .read(cx)
                .jumpserver_server(server)
                .map(|saved| saved.secret())
        {
            let value = secret.as_str().to_string();
            self.store.update(cx, |store, cx| {
                store.save_secret(secret_ref, Some(value), cx)
            });
        }
        let drafts: Vec<(HostDraft, String, Option<HostOs>)> = rows
            .iter()
            .map(|(entry, line)| host_draft(entry, line, server))
            .collect();
        // Every host of the import, in one go.
        let (_, failures) = self.store.update(cx, |store, cx| {
            store.capture_failures(cx, |store, cx| {
                store.in_one_transaction(cx, |store, cx| {
                    for (draft, group, os) in &drafts {
                        let plan = store
                            .resolve_group_path(group)
                            .ok()
                            .and_then(|plan| store.place_group(plan, cx));
                        let mut draft = draft.clone();
                        draft.group = plan;
                        if let Ok(draft) = draft.validated() {
                            let id = store.insert(draft, cx);
                            if let Some(os) = os {
                                store.set_host_os(id, Some(*os), cx);
                            }
                        }
                    }
                })
            })
        });
        let outcome = ImportOutcome {
            hosts: drafts.len(),
            failed: !failures.is_empty(),
        };
        on_imported(outcome, window, cx);
        true
    }

    /// The source the rows are entered through: the picked source when one
    /// is, a saved one of this bastion, or a new one. The form's address
    /// and login (the ones that just worked) are written over it.
    fn source_for_bastion(&self, base_url: &str, cx: &mut Context<Self>) -> JumpServerServerId {
        let auth = form_auth(self, cx);
        let draft = source_draft(base_url);
        if let Some(id) = self.chosen {
            let mut draft = self
                .store
                .read(cx)
                .jumpserver_server(id)
                .map(|saved| saved.draft())
                .unwrap_or_else(|| draft.clone());
            draft.base_url = base_url.trim().to_string().into();
            draft.auth = auth;
            self.store.update(cx, |store, cx| {
                store.update_jumpserver_server(id, draft, cx)
            });
            return id;
        }
        let saved = self
            .store
            .read(cx)
            .jumpserver_servers()
            .iter()
            .find(|saved| saved.draft().is_same(&draft))
            .map(|saved| saved.id);
        if let Some(id) = saved {
            // One source per bastion: a login typed now replaces the one it
            // was saved with, so its hosts log in as this import does.
            let mut draft = draft;
            draft.auth = auth;
            self.store.update(cx, |store, cx| {
                store.update_jumpserver_server(id, draft, cx)
            });
            return id;
        }
        let mut draft = draft;
        draft.auth = auth;
        self.store
            .update(cx, |store, cx| store.insert_jumpserver_server(draft, cx))
    }

    /// The inputs of one row, made the first time it is drawn: a bastion
    /// can name thousands of assets, and each input holds window listeners
    /// of its own. A row already imported keeps plain text.
    fn make_editors(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(place) = self.rows.get(ix).copied() else {
            return;
        };
        let Some(entry) = self.entries.get(place.entry) else {
            return;
        };
        let Some(line_ix) = place.line else {
            return;
        };
        let Some(line) = entry.lines.get(line_ix) else {
            return;
        };
        if line.existing || line.editors.is_some() {
            return;
        }
        let (asset_id, address) = (entry.asset.asset_id.clone(), entry.asset.address.clone());
        let (name, group) = (line.name.clone(), line.group.clone());
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(address)
                .default_value(name)
        });
        let group = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t!("jumpserver.preview.group_placeholder"))
                .default_value(group)
        });
        let subscriptions = [
            self.watch(
                &name,
                &asset_id,
                line_ix,
                |line, value| line.name = value,
                cx,
            ),
            self.watch(
                &group,
                &asset_id,
                line_ix,
                |line, value| line.group = value,
                cx,
            ),
        ];
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.asset.asset_id == asset_id)
            && let Some(line) = entry.lines.get_mut(line_ix)
        {
            line.editors = Some(RowEditors {
                name,
                group,
                _subscriptions: subscriptions,
            });
        }
    }

    /// Write an input's text into its line as it is typed, and keep the
    /// line in view when Tab reaches it. A line is found by what it is,
    /// not by where it stands: rows take their places as the accounts come
    /// in.
    fn watch(
        &self,
        input: &Entity<InputState>,
        asset: &str,
        line: usize,
        write: fn(&mut Line, String),
        cx: &mut Context<Self>,
    ) -> Subscription {
        let asset = asset.to_string();
        cx.subscribe(
            input,
            move |this, input, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    let value = input.read(cx).value().to_string();
                    this.change_line(&asset, line, |line| write(line, value));
                    cx.notify();
                }
                InputEvent::Focus => {
                    if let Some(ix) = this.change_line(&asset, line, |_| {}) {
                        this.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
                    }
                }
                _ => {}
            },
        )
    }

    fn render_form(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.working.is_some();
        let fixed = busy;
        let plain = |state: &Entity<InputState>, id: &'static str, disabled: bool| {
            Input::new(state).id(id).small().disabled(disabled)
        };
        let secret = |this: &Self, id: &'static str| {
            Input::new(&this.secret)
                .id(id)
                .small()
                .mask_toggle()
                .content_type(InputContentType::Password)
                .disabled(this.working.is_some())
        };
        let note = match self.password_auth {
            true => t!("jumpserver.form.note_password"),
            false => t!("jumpserver.form.note_key"),
        };
        Form::new()
            .child(
                Field::new().label(t!("jumpserver.form.source")).child(
                    div()
                        .id("jms-source")
                        .test_support()
                        .w_full()
                        .child(Select::new(&self.source).small().disabled(busy)),
                ),
            )
            .child(
                Field::new()
                    .label(t!("jumpserver.form.url"))
                    .required(true)
                    .child(plain(&self.url, "jms-url", busy)),
            )
            .child(
                Field::new().label(t!("jumpserver.form.auth")).child(
                    div()
                        .id("jms-auth")
                        .test_support()
                        .w_full()
                        .child(Select::new(&self.auth).small().disabled(fixed)),
                ),
            )
            .child(
                Field::new()
                    .label(match self.password_auth {
                        true => t!("jumpserver.form.user"),
                        false => t!("jumpserver.form.key_id"),
                    })
                    .required(true)
                    .child(match self.password_auth {
                        true => plain(&self.user, "jms-user", fixed),
                        false => plain(&self.user, "jms-key-id", fixed),
                    }),
            )
            .child(
                Field::new()
                    .label(t!("jumpserver.form.secret"))
                    .required(!self.saved_secret_in_use(cx))
                    .child(match self.password_auth {
                        true => secret(self, "jms-password"),
                        false => secret(self, "jms-key-secret"),
                    }),
            )
            .child(
                Field::new().child(
                    div()
                        .id("jms-form-note")
                        .test_support()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(note),
                ),
            )
    }

    /// What stands where the rows will be, while the tree is read.
    fn render_progress(&self, cx: &App) -> impl IntoElement {
        h_flex()
            .id("jms-progress")
            .test_support()
            .gap_2()
            .justify_center()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(Spinner::new().small())
            .child(t!("jumpserver.preview.loading"))
    }

    /// What stands above the table while the accounts are read: how far
    /// they have come, and how long it has taken.
    fn render_status(&self, cx: &App) -> impl IntoElement {
        let (done, total) = self.accounted();
        let elapsed = self
            .started
            .map(|started| started.elapsed().as_secs())
            .unwrap_or_default();
        h_flex()
            .id("jms-status-line")
            .test_support()
            .gap_2()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(Spinner::new().small())
            .child(t!(
                "jumpserver.preview.reading_accounts",
                done = done.to_string(),
                total = total.to_string(),
                elapsed = elapsed_text(elapsed)
            ))
    }

    /// Nothing was read: say so, and where to look, rather than leave the
    /// loading spinner turning for good.
    fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let orgs = !self.orgs.is_empty();
        v_flex()
            .id("jms-empty")
            .test_support()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .text_sm()
            .child(
                div()
                    .text_color(theme.foreground)
                    .child(t!("jumpserver.preview.empty.title")),
            )
            .child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(t!("jumpserver.preview.empty.hint")),
            )
            .when(orgs, |view| {
                view.child(
                    Button::new("jms-pick-org")
                        .ghost()
                        .small()
                        .label(t!("jumpserver.preview.pick_org"))
                        .on_click(cx.listener(|this, _, _, cx| this.pick_org(cx))),
                )
            })
            .into_any_element()
    }

    /// The requests the read made lately: what it was doing when it is
    /// slow, or when something went wrong, since nothing else says.
    fn render_requests(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.show_requests;
        let label = match shown {
            true => t!("jumpserver.preview.requests.hide"),
            false => t!("jumpserver.preview.requests.show"),
        };
        h_flex().w_full().justify_end().child(
            Button::new("jms-requests")
                .ghost()
                .small()
                .label(label)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_requests = !this.show_requests;
                    cx.notify();
                })),
        )
    }

    fn render_requests_detail(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if !self.show_requests {
            return None;
        }
        let theme = cx.theme();
        let lines: Vec<SharedString> = self
            .requests
            .iter()
            .rev()
            .take(6)
            .map(|trace| trace_text(trace).into())
            .collect();
        Some(
            v_flex()
                .id("jms-requests-detail")
                .test_support()
                .w_full()
                .gap_1()
                .child(
                    h_flex().w_full().justify_end().child(
                        Button::new("jms-copy-requests")
                            .ghost()
                            .small()
                            .label(t!("jumpserver.preview.requests.copy"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let text = this
                                    .requests
                                    .iter()
                                    .map(trace_text)
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                cx.write_to_clipboard(ClipboardItem::new_string(text));
                            })),
                    ),
                )
                .children(lines.into_iter().map(|line| {
                    div()
                        .text_xs()
                        .truncate()
                        .font_family(theme.mono_font_family.clone())
                        .text_color(theme.muted_foreground)
                        .child(line)
                })),
        )
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let selectable = self.selectable();
        let all = selectable > 0 && self.import_count() == selectable;
        let theme = cx.theme();
        row_frame(
            h_flex()
                .id("jms-header")
                .h(rems(2.25))
                .border_b_1()
                .border_color(theme.border)
                .text_xs()
                .text_color(theme.muted_foreground),
            Checkbox::new("jms-select-all")
                .small()
                .checked(all)
                .disabled(selectable == 0)
                .accessibility_label(t!("jumpserver.preview.select_all"))
                .on_click(cx.listener(move |this, _: &bool, _, cx| this.set_all_selected(!all, cx)))
                .into_any_element(),
            [
                t!("jumpserver.preview.column.name"),
                t!("jumpserver.preview.column.group"),
                t!("jumpserver.preview.column.address"),
                t!("jumpserver.preview.column.port"),
                t!("jumpserver.preview.column.account"),
                t!("jumpserver.preview.column.status"),
            ]
            .map(|label| div().truncate().child(label).into_any_element()),
        )
    }

    fn render_row(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(place) = self.rows.get(ix).copied() else {
            return div().into_any_element();
        };
        let Some(entry) = self.entries.get(place.entry) else {
            return div().into_any_element();
        };
        let line = place.line.and_then(|line| entry.lines.get(line));
        let (asset_id, address, port) = (
            entry.asset.asset_id.clone(),
            entry.asset.address.clone(),
            entry.asset.ssh_port,
        );
        let asset_name = entry.asset.name.clone();
        let group_path = entry.group.clone();
        let existing = line.is_some_and(|line| line.existing);
        let failed = entry.read == Detail::Failed;
        let pending = line.is_none() && entry.read == Detail::Pending;
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let danger = theme.danger;
        let text = |id: &'static str, value: String| {
            let full = value.clone();
            div()
                .id((id, ix))
                .test_support()
                .aria_label(value.clone())
                .truncate()
                .text_color(muted)
                .tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
                .child(value)
                .into_any_element()
        };
        let editors = line
            .and_then(|line| line.editors.as_ref())
            .filter(|_| !existing);
        let name_value = line
            .map(|line| line.name.clone())
            .unwrap_or_else(|| asset_name.clone());
        let label = name_value.clone();
        let group_value = line
            .map(|line| line.group.clone())
            .unwrap_or_else(|| group_path.clone());
        let name = match editors {
            Some(editors) => Input::new(&editors.name)
                .id(("jms-name", ix))
                .small()
                .into_any_element(),
            None => text("jms-name", name_value),
        };
        let group = match editors {
            Some(editors) => Input::new(&editors.group)
                .id(("jms-group", ix))
                .small()
                .into_any_element(),
            None => text("jms-group", group_value),
        };
        // The account cell: the one this row is, or what is being read.
        let account_text = match (line, entry.read) {
            (Some(line), _) => match line.account.username.is_empty() {
                true => line.account.alias.clone(),
                false => line.account.username.clone(),
            },
            (None, Detail::Pending) => t!("jumpserver.preview.pending").to_string(),
            (None, _) => String::new(),
        };
        let account = div()
            .id(("jms-account", ix))
            .test_support()
            .aria_label(account_text.clone())
            .truncate()
            .text_color(muted)
            .child(account_text)
            .into_any_element();
        // The status: 新增, 已导入, 读取中…, 读取失败.
        let (status_text, color) = match (line, entry.read) {
            (Some(line), _) if line.existing => (t!("jumpserver.preview.existing"), Some(muted)),
            (Some(_), _) => (t!("jumpserver.preview.new"), None),
            (None, Detail::Pending) => (t!("jumpserver.preview.pending"), Some(muted)),
            (None, _) => (t!("jumpserver.preview.failed"), Some(danger)),
        };
        let status = div()
            .id(("jms-status", ix))
            .test_support()
            .aria_label(status_text.clone())
            .when_some(color, |status, color| status.text_color(color))
            .child(status_text)
            .into_any_element();
        let address = div()
            .id(("jms-address", ix))
            .test_support()
            .aria_label(address.clone())
            .min_w_0()
            .truncate()
            .font_family(theme.mono_font_family.clone())
            .when(existing || line.is_none(), |address| {
                address.text_color(muted)
            })
            .child(address)
            .into_any_element();
        let port = div()
            .id(("jms-port", ix))
            .font_family(theme.mono_font_family.clone())
            .when(existing || line.is_none(), |port| port.text_color(muted))
            .child(port.map(|port| port.to_string()).unwrap_or_default())
            .into_any_element();
        let checked = match line {
            Some(line) => line.will_import(),
            None => entry.want && pending,
        };
        let key = (asset_id, place.line);
        let checkbox = Checkbox::new(("jms-select", ix))
            .small()
            .checked(checked)
            .disabled(existing || failed)
            .accessibility_label(label)
            .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                this.set_selected(&key.0, key.1, *checked, cx)
            }))
            .into_any_element();
        // `test_support()` would wrap the frame in an `Observed`; the cells
        // carry the ids a test finds the row by.
        row_frame(
            h_flex()
                .id(("jms-row", ix))
                .h(rems(ROW_HEIGHT))
                .border_b_1()
                .border_color(theme.border)
                .text_sm(),
            checkbox,
            [name, group, address, port, account, status],
        )
        .into_any_element()
    }

    /// The table's box: the header over the rows, or over what stands in
    /// for them while they are read, or over what says nothing was read.
    /// Its height does not change, so the dialog does not jump.
    fn render_table(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rem = window.rem_size();
        let height = (window.viewport_size().height * 0.45)
            .max(rems(10.).to_pixels(rem))
            .min(rems(26.).to_pixels(rem));
        let reading = self.working == Some(Working::Assets);
        let waiting = reading && self.entries.is_empty();
        let content: AnyElement = if waiting {
            self.render_progress(cx).into_any_element()
        } else if self.entries.is_empty() {
            self.render_empty(cx)
        } else {
            uniform_list(
                "jms-list",
                self.rows.len(),
                cx.processor(|this, range: std::ops::Range<usize>, window, cx| {
                    range
                        .map(|ix| {
                            this.make_editors(ix, window, cx);
                            this.render_row(ix, cx)
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .size_full()
            .track_scroll(&self.scroll)
            .into_any_element()
        };
        let status = (reading && !self.entries.is_empty()).then(|| self.render_status(cx));
        let theme = cx.theme();
        let (border, radius) = (theme.border, theme.radius);
        let body = div()
            .id("jms-rows")
            .test_support()
            .relative()
            .flex_1()
            .min_h_0()
            .child(content)
            .vertical_scrollbar(&self.scroll);
        v_flex().gap_1().children(status).child(
            v_flex()
                .h(height)
                .border_1()
                .border_color(border)
                .rounded(radius)
                .overflow_hidden()
                .child(self.render_header(cx))
                .child(body),
        )
    }

    /// The organization step: every organization the account belongs to,
    /// ticked ones read together. Only the picked source's organization
    /// starts ticked; the rest are one click away.
    fn render_orgs(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let all = !self.orgs.is_empty() && self.org_selected.iter().all(|selected| *selected);
        let busy = self.working.is_some();
        let rows: Vec<(usize, String, bool)> = self
            .orgs
            .iter()
            .enumerate()
            .map(|(ix, org)| (ix, org.name.clone(), self.org_selected[ix]))
            .collect();
        Form::new().child(
            Field::new().label(t!("jumpserver.org.label")).child(
                div().id("jms-org").test_support().w_full().child(
                    v_flex()
                        .gap_2()
                        .child(
                            h_flex()
                                .id("jms-org-all-row")
                                .gap_2()
                                .items_center()
                                .child(
                                    Checkbox::new("jms-org-all")
                                        .small()
                                        .checked(all)
                                        .disabled(busy)
                                        .accessibility_label(t!("jumpserver.preview.select_all"))
                                        .on_click(cx.listener(
                                            move |this, checked: &bool, _, cx| {
                                                this.org_selected.fill(*checked);
                                                cx.notify();
                                            },
                                        )),
                                )
                                .child(div().text_sm().child(t!("jumpserver.preview.select_all"))),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(t!("jumpserver.org.multi_hint")),
                        )
                        .child(
                            v_flex()
                                .id("jms-org-list")
                                .max_h(rems(18.))
                                .overflow_y_scroll()
                                .children(rows.into_iter().map(|(ix, name, checked)| {
                                    h_flex()
                                        .id(("jms-org-row", ix))
                                        .gap_2()
                                        .items_center()
                                        .child(
                                            Checkbox::new(("jms-org-item", ix))
                                                .small()
                                                .checked(checked)
                                                .disabled(busy)
                                                .accessibility_label(name.clone())
                                                .on_click(cx.listener(
                                                    move |this, checked: &bool, _, cx| {
                                                        if let Some(selected) =
                                                            this.org_selected.get_mut(ix)
                                                        {
                                                            *selected = *checked;
                                                        }
                                                        cx.notify();
                                                    },
                                                )),
                                        )
                                        .child(div().text_sm().child(name))
                                })),
                        ),
                ),
            ),
        )
    }

    fn render_error(&self, cx: &App) -> Option<impl IntoElement> {
        self.error.as_ref().map(|error| {
            div()
                .id("jms-error")
                .test_support()
                .aria_label(error.clone())
                .text_sm()
                .text_color(cx.theme().danger)
                .child(error.clone())
        })
    }
}

impl Render for JumpServerDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let note = t!("jumpserver.note");
        v_flex()
            .id("jumpserver-dialog")
            .w_full()
            .gap_3()
            .child(
                div()
                    .id("jms-note-top")
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(note),
            )
            .children(self.render_error(cx))
            .map(|view| match self.step {
                Step::Form => view.child(self.render_form(cx)),
                Step::Orgs => view.child(self.render_orgs(cx)),
                Step::Preview => view
                    .child(self.render_table(window, cx))
                    .child(self.render_requests(cx))
                    .children(self.render_requests_detail(cx)),
            })
    }
}

impl Drop for JumpServerDialog {
    fn drop(&mut self) {
        // A dialog that closes while a slow bastion is still answering
        // does not keep a worker on it: the read stops between two assets.
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The columns, the same for the header and every row: the checkbox, then
/// 名称, 分组, 地址, 端口, 账号, 状态.
fn row_frame(frame: Stateful<Div>, checkbox: AnyElement, cells: [AnyElement; 6]) -> Stateful<Div> {
    let [name, group, address, port, account, status] = cells;
    let cell = |width: Option<f32>, child: AnyElement| {
        div()
            .h_full()
            .flex()
            .items_center()
            .min_w_0()
            .map(|cell| match width {
                Some(width) => cell.w(rems(width)).flex_shrink_0(),
                None => cell.flex_1(),
            })
            .child(child)
    };
    frame
        .w_full()
        .px_2()
        .gap_2()
        .child(cell(Some(1.25), checkbox))
        .child(cell(None, name))
        .child(cell(None, group))
        .child(cell(None, address))
        .child(cell(Some(3.5), port))
        .child(cell(Some(9.), account))
        .child(cell(Some(4.5), status))
}

/// The source a form names: one bastion, named after its host. The
/// authentication is the caller's to fill in.
fn source_draft(base_url: &str) -> JumpServerServerDraft {
    let name = url::Url::parse(base_url)
        .ok()
        .and_then(|url| {
            url.host_str()
                .filter(|host| !host.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| base_url.trim().to_string());
    JumpServerServerDraft {
        name: name.into(),
        base_url: base_url.trim().to_string().into(),
        auth: JumpServerAuth::Password {
            username: String::new().into(),
        },
        ssh_port: 2222,
    }
}

/// How the form says to call the bastion.
fn form_auth(dialog: &JumpServerDialog, cx: &App) -> JumpServerAuth {
    let user = dialog.user.read(cx).value().trim().to_string();
    match dialog.password_auth {
        true => JumpServerAuth::Password {
            username: user.into(),
        },
        false => JumpServerAuth::AccessKey { id: user.into() },
    }
}

/// The form's values as the background thread takes them: the keychain
/// handle rather than a read, since reading one blocks. Cloned for each
/// organization read: the keychain is read once per organization.
#[derive(Clone)]
struct FormSnapshot {
    base_url: String,
    password_auth: bool,
    user: String,
    typed: String,
    /// The saved source's secret entry, when a saved source is picked and
    /// no secret was typed.
    saved: Option<crate::secrets::SecretRef>,
    secrets: crate::secrets::SharedSecretStore,
}

/// The credentials the form describes, with the keychain read here on the
/// background thread: the typed secret first, the saved one otherwise.
fn resolve_credentials(snapshot: FormSnapshot) -> Result<Credentials, SharedString> {
    if snapshot.base_url.is_empty() {
        return Err(t!("jumpserver.form.no_url"));
    }
    let secret = match (snapshot.typed.is_empty(), snapshot.saved) {
        (false, _) => Some(Zeroizing::new(snapshot.typed)),
        (true, Some(saved)) => snapshot
            .secrets
            .get(&saved)
            .map_err(|error| secret_error(&error))?
            .filter(|secret| !secret.is_empty()),
        (true, None) => None,
    };
    let auth = match snapshot.password_auth {
        true => {
            if snapshot.user.is_empty() {
                return Err(t!("jumpserver.form.no_user"));
            }
            let password = secret.ok_or_else(|| t!("jumpserver.form.no_secret"))?;
            Auth::Password {
                username: snapshot.user,
                password,
            }
        }
        false => {
            if snapshot.user.is_empty() {
                return Err(t!("jumpserver.form.no_key_id"));
            }
            let secret = secret.ok_or_else(|| t!("jumpserver.form.no_secret"))?;
            Auth::AccessKey {
                id: snapshot.user,
                secret,
            }
        }
    };
    Ok(Credentials {
        base_url: snapshot.base_url,
        org: None,
        auth,
    })
}

/// A row's name: the asset's, with the account in brackets when the asset
/// has several, so two rows of one asset do not look alike.
pub(crate) fn row_name(asset: &AssetRow, account: &AccountRow, several: bool) -> String {
    match several && !account.username.is_empty() {
        true => t!(
            "jumpserver.preview.name_with_account",
            name = asset.name.as_str(),
            account = account.username.as_str()
        )
        .to_string(),
        false => asset.name.clone(),
    }
}

impl Line {
    fn will_import(&self) -> bool {
        self.selected && !self.existing
    }
}

/// A duration as the interface says it: seconds under a minute, minutes
/// and seconds over.
fn elapsed_text(seconds: u64) -> String {
    match seconds {
        0..=59 => t!(
            "jumpserver.preview.elapsed_seconds",
            count = seconds.to_string()
        )
        .to_string(),
        seconds => t!(
            "jumpserver.preview.elapsed_minutes",
            minutes = (seconds / 60).to_string(),
            seconds = (seconds % 60).to_string()
        )
        .to_string(),
    }
}

/// One request as the table says it: what was asked, what came back, and
/// how long it took.
fn trace_text(trace: &Trace) -> String {
    let target = match trace.target.strip_prefix("/api/v1/") {
        Some(target) => target,
        None => trace.target.as_str(),
    };
    let status = match trace.status {
        0 => t!("jumpserver.preview.no_response").to_string(),
        status => status.to_string(),
    };
    let seconds = t!(
        "jumpserver.preview.seconds",
        seconds = format!("{:.1}", trace.elapsed.as_secs_f32())
    );
    format!("{} {}  {}  {seconds}", trace.method, target, status)
}

/// The host a line adds: at the asset's own address and port, for show and
/// for the tree, entered through the bastion, its shell alone (the
/// sidebar's tools stay off). The platform the bastion named is the mark
/// until the terminal's own probe, which koko lets run beside the shell,
/// names the system itself.
fn host_draft(
    entry: &Entry,
    line: &Line,
    server: JumpServerServerId,
) -> (HostDraft, String, Option<HostOs>) {
    let mut draft = HostDraft::new(
        line.name.trim().to_string(),
        entry.asset.address.clone(),
        entry.asset.ssh_port.unwrap_or(22),
        line.account.username.trim().to_string(),
        AuthKind::NoPassword,
        None,
    )
    .with_route(Route::JumpServer({
        let route = JumpServerRoute::new(
            server,
            entry.asset.asset_id.clone(),
            line.account.alias.clone(),
        );
        match entry.org.as_ref() {
            Some(org) => route.with_org(org.id.clone()),
            None => route,
        }
    }));
    draft.shell_only = true;
    let os = entry
        .asset
        .platform
        .as_deref()
        .and_then(host_os_of_platform);
    (draft, line.group.clone(), os)
}

/// Open the wizard, reading through `fetcher`. Once the user imports, the
/// outcome goes to `on_imported`, and focus goes back to `return_focus`.
pub fn open_jumpserver_import_dialog(
    store: Entity<HostStore>,
    fetcher: Arc<dyn JumpServerFetch>,
    on_imported: ImportHandler,
    return_focus: FocusHandle,
    window: &mut Window,
    cx: &mut App,
) {
    let view = cx.new(|cx| JumpServerDialog::new(store, fetcher, window, cx));
    window.open_dialog(cx, move |dialog, window, cx| {
        let count = view.read(cx).import_count();
        let viewport = window.viewport_size();
        let return_focus = return_focus.clone();
        let on_imported = on_imported.clone();
        let step = view.read(cx).step;
        let dialog = dialog
            .title(t!("jumpserver.title"))
            .w(rems(72.)
                .to_pixels(window.rem_size())
                .min(viewport.width * 0.94))
            .margin_top(viewport.height * 0.05)
            .max_h(viewport.height * 0.9)
            .overlay_closable(false)
            .child(view.clone());
        let busy = view.read(cx).working.is_some();
        let none_selected = view.read(cx).orgs.is_empty()
            || !view.read(cx).org_selected.iter().any(|selected| *selected);
        let cancel = DialogClose::new().trigger(|button| button.label(t!("common.cancel")));
        // The footer every import dialog has: Cancel, then the step's primary
        // action, both the default size, right-aligned by `DialogFooter`.
        let footer = match step {
            Step::Form => {
                let view = view.clone();
                DialogFooter::new().child(cancel).child(
                    DialogAction::new().child(
                        Button::new("jms-connect")
                            .primary()
                            .label(t!("jumpserver.form.connect"))
                            .loading(busy)
                            .disabled(busy)
                            .on_click(move |_, window, cx| {
                                view.update(cx, |view, cx| view.connect(window, cx))
                            }),
                    ),
                )
            }
            Step::Preview => DialogFooter::new().child(cancel).child(
                DialogAction::new().child(
                    Button::new("commit")
                        .primary()
                        .label(tn!("jumpserver.import.commit", count))
                        .disabled(count == 0),
                ),
            ),
            Step::Orgs => {
                let view = view.clone();
                DialogFooter::new().child(cancel).child(
                    DialogAction::new().child(
                        Button::new("jms-next")
                            .primary()
                            .label(t!("jumpserver.org.next"))
                            .disabled(busy || none_selected)
                            .on_click(move |_, _window, cx| {
                                view.update(cx, |view, cx| view.read_assets(cx))
                            }),
                    ),
                )
            }
        };
        let view_commit = view.clone();
        dialog
            .footer(footer)
            .on_ok(move |_, window, cx| {
                view_commit.update(cx, |view, cx| view.commit(&on_imported, window, cx))
            })
            .on_close(move |_, window, cx| {
                dismiss_form_error(window, cx);
                return_focus.focus(window, cx);
            })
    });
}
