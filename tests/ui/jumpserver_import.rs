//! 从 JumpServer 导入: the wizard reads a bastion host (through a fake
//! here, as the SFTP tabs read fake filesystems), picks the organization
//! and the assets, and adds them as hosts entered through it.

use shellrs::app::ImportJumpServer;
use shellrs::host::{AuthKind, HostData, HostOs, JumpServerAuth, JumpServerRoute, Route};
use shellrs::jumpserver::{
    AccountRow, AssetRow, Credentials, FetchError, Fetched, JumpServerFetch, OrgChoice, OrgNode,
    Read, Reading,
};
use shellrs::secrets::InMemorySecretStore;

use crate::support::*;

fn account(id: &str, username: &str) -> AccountRow {
    AccountRow {
        id: id.into(),
        alias: id.into(),
        username: username.into(),
    }
}

fn asset(asset_id: &str, name: &str, address: &str, platform: &str) -> AssetRow {
    AssetRow {
        asset_id: asset_id.into(),
        name: name.into(),
        address: address.into(),
        ssh_port: None,
        platform: Some(platform.into()),
        nodes: vec!["node-1".into()],
        is_active: true,
        accounts: Vec::new(),
    }
}

/// The tree the fake bastion names: two assets, the first entered with two
/// accounts.
fn fake_tree() -> Fetched {
    Fetched {
        nodes: vec![OrgNode {
            id: "node-1".into(),
            path: "生产/华东".into(),
        }],
        assets: vec![
            asset("asset-1", "web-01", "10.0.1.1", "CentOS 7.9"),
            asset("asset-2", "db-01", "10.0.1.2", "Ubuntu"),
        ],
    }
}

/// A bastion the test stands in for: what its org step offers, the tree a
/// read finds, and the detail of each asset.
struct FakeBastion {
    orgs: Vec<OrgChoice>,
    tree: Fetched,
    /// A tree for one organization, when it differs from `tree`: what a
    /// multi-organization read sees.
    trees_by_org: Vec<(String, Fetched)>,
    details: Vec<(String, Result<AssetRow, FetchError>)>,
    /// Wait for ever after the details instead of ending the read: what a
    /// slow bastion looks like while the table is still filling in.
    hold: bool,
}

impl FakeBastion {
    fn stored() -> Self {
        Self {
            orgs: vec![
                OrgChoice {
                    id: "org-1".into(),
                    name: "默认组织".into(),
                },
                OrgChoice {
                    id: "org-2".into(),
                    name: "生产".into(),
                },
            ],
            tree: fake_tree(),
            trees_by_org: Vec::new(),
            details: vec![
                (
                    "asset-1".into(),
                    Ok(AssetRow {
                        accounts: vec![
                            account("acc-root", "root"),
                            account("acc-deploy", "deploy"),
                        ],
                        ssh_port: Some(22),
                        ..asset("asset-1", "web-01", "10.0.1.1", "CentOS 7.9")
                    }),
                ),
                (
                    "asset-2".into(),
                    Ok(AssetRow {
                        accounts: vec![account("acc-root", "root")],
                        ssh_port: Some(2222),
                        ..asset("asset-2", "db-01", "10.0.1.2", "Ubuntu")
                    }),
                ),
            ],
            hold: false,
        }
    }
}

impl JumpServerFetch for FakeBastion {
    fn orgs(
        &self,
        credentials: Credentials,
    ) -> futures::future::BoxFuture<'static, Result<Vec<OrgChoice>, FetchError>> {
        let orgs = self.orgs.clone();
        Box::pin(async move {
            assert_eq!(credentials.base_url, "https://jms.example.com");
            Ok(orgs)
        })
    }

    fn fetch(
        &self,
        read: Read,
        progress: async_channel::Sender<Reading>,
    ) -> futures::future::BoxFuture<'static, Result<(), FetchError>> {
        let org = read.credentials.org.clone();
        let tree = self
            .trees_by_org
            .iter()
            .find(|(org_id, _)| Some(org_id.as_str()) == org.as_deref())
            .map(|(_, tree)| tree.clone())
            .unwrap_or_else(|| self.tree.clone());
        let details = self.details.clone();
        let hold = self.hold;
        Box::pin(async move {
            progress
                .send(Reading::Tree {
                    org: org.clone(),
                    fetched: tree,
                    requests: Vec::new(),
                })
                .await
                .ok();
            for (id, detail) in details {
                progress
                    .send(Reading::Detail {
                        org: org.clone(),
                        id,
                        detail,
                        requests: Vec::new(),
                    })
                    .await
                    .ok();
            }
            if hold {
                futures::future::pending::<()>().await;
            }
            Ok(())
        })
    }
}

/// Open the wizard with the fake bastion reading it.
fn open_wizard(
    cx: &mut TestAppContext,
    handle: WindowHandle<Root>,
    workspace: &Entity<Workspace>,
    fetcher: FakeBastion,
) {
    let workspace = workspace.clone();
    in_frame(cx, handle, |window, cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_jumpserver_import(std::sync::Arc::new(fetcher), window, cx)
        });
    });
}

/// Fill the form with the bastion's login.
fn fill_form(cx: &mut TestAppContext, handle: WindowHandle<Root>) {
    in_frame(cx, handle, |window, cx| {
        for (field, text) in [
            ("jms-url", "https://jms.example.com"),
            ("jms-user", "admin"),
            ("jms-password", "the-password"),
        ] {
            window.click(field, cx);
            window.input(text, cx);
        }
    });
}

/// Connect, pick the first organization, read its assets, and wait for the
/// rows.
async fn read_rows(cx: &mut TestAppContext, handle: WindowHandle<Root>) {
    in_frame(cx, handle, |window, cx| window.click("jms-connect", cx));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-next").is_some()
    })
    .await;
    in_frame(cx, handle, |window, cx| window.click("jms-next", cx));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find(("jms-status", 0usize)).is_some()
    })
    .await;
}

#[gpui_kit::test]
async fn assets_are_imported_as_hosts_entered_through_the_bastion(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let store = HostStore::empty().with_secrets(secrets.clone());
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_wizard(cx, handle, &workspace, FakeBastion::stored());
    fill_form(cx, handle);
    read_rows(cx, handle).await;

    in_frame(cx, handle, |window, _| {
        // Group order then name: db-01, then web-01's two accounts. The
        // first account of each asset is picked, the second is not.
        let picked: Vec<_> = (0..3usize)
            .map(|ix| window.find(("jms-select", ix)).checked())
            .collect();
        assert_eq!(picked, [Some(true), Some(true), Some(false)]);
        assert_eq!(window.find("jms-select-all").checked(), Some(false));
        assert_eq!(window.find(("jms-status", 0usize)).label(), Some("新主机"));
        // The group is an editable field: its value is the node's path.
        assert_eq!(
            window.find(("jms-group", 0usize)).value(),
            Some("生产/华东")
        );
    });

    in_frame(cx, handle, |window, cx| window.click("commit", cx));
    cx.run_until_parked();

    workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        let hosts = store.hosts();
        // The unchecked account of web-01 is left out.
        let names: Vec<&str> = hosts.iter().map(|host| host.name.as_ref()).collect();
        assert!(names.contains(&"db-01"), "{names:?}");
        assert!(names.contains(&"web-01（root）"), "{names:?}");
        assert!(!names.contains(&"web-01（deploy）"), "{names:?}");
        assert_eq!(hosts.len(), 2);
        for host in hosts {
            assert!(
                host.shell_only,
                "a bastion serves one channel per connection"
            );
            let Route::JumpServer(jump) = &host.route else {
                panic!("{:?}", host.route);
            };
            assert_eq!(jump.account, "acc-root");
            match host.name.as_ref() {
                "db-01" => {
                    assert_eq!(jump.asset, "asset-2");
                    assert_eq!(host.port, 2222);
                }
                _ => assert_eq!(jump.asset, "asset-1"),
            }
            // The platform the bastion named is the tree's mark: a host
            // behind one is not probed.
            assert!(host.os.is_some(), "{}", host.name);
            assert_eq!(store.group_path(host.group.unwrap()), "生产 / 华东");
        }
        // The source and its secret: one, under the typed password.
        let [server] = store.jumpserver_servers() else {
            panic!("{:?}", store.jumpserver_servers());
        };
        assert_eq!(server.base_url.as_ref(), "https://jms.example.com");
        assert_eq!(server.ssh_port, 2222);
        assert!(matches!(
            &server.auth,
            JumpServerAuth::Password { username } if username.as_ref() == "admin"
        ));
        let saved = secrets.get(&server.secret()).unwrap();
        assert_eq!(saved.as_deref().map(String::as_str), Some("the-password"));
    });
}

#[gpui_kit::test]
async fn a_row_of_an_already_imported_account_is_not_offered_again(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let mut store = HostStore::empty().with_secrets(secrets.clone());
    // The source and one of its assets, as an earlier import left them.
    // Through the data's own methods: the store's settle a context.
    let server = HostData::insert_jumpserver_server(
        &mut store,
        shellrs::host::JumpServerServerDraft {
            name: "jms.example.com".into(),
            base_url: "https://jms.example.com".into(),
            auth: JumpServerAuth::Password {
                username: "admin".into(),
            },
            ssh_port: 2222,
        },
    );
    HostData::insert(
        &mut store,
        shellrs::host::HostDraft::new(
            "web-01（root）",
            "10.0.1.1",
            22,
            "root",
            AuthKind::NoPassword,
            None,
        )
        .with_route(Route::JumpServer(
            JumpServerRoute::new(server, "asset-1", "acc-root").with_org("org-1"),
        )),
    );
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_wizard(cx, handle, &workspace, FakeBastion::stored());
    fill_form(cx, handle);
    read_rows(cx, handle).await;

    // The web-01 root row is marked 已导入 and cannot be ticked; db-01 is
    // new. The source written on import is the saved one, not a twin.
    in_frame(cx, handle, |window, _| {
        let imported = (0..3usize)
            .find(|ix| {
                window
                    .find(("jms-status", *ix))
                    .label()
                    .is_some_and(|status| status == "已导入")
            })
            .expect("the imported row is marked");
        assert_eq!(window.find(("jms-select", imported)).checked(), Some(false));
    });

    in_frame(cx, handle, |window, cx| window.click("commit", cx));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        let names: Vec<&str> = store
            .hosts()
            .iter()
            .map(|host| host.name.as_ref())
            .collect();
        assert_eq!(names.len(), 2, "{names:?}");
        assert_eq!(store.jumpserver_servers().len(), 1, "no twin source");
        let saved = store.jumpserver_server(server).unwrap();
        assert!(matches!(
            &saved.auth,
            JumpServerAuth::Password { username } if username.as_ref() == "admin"
        ));
        assert_eq!(
            secrets
                .get(&saved.secret())
                .unwrap()
                .as_deref()
                .map(String::as_str),
            Some("the-password")
        );
    });
}

/// Several organizations ticked at once: their trees are read together,
/// their groups are told apart by the organization's name, and every host
/// is entered through its own organization's source.
#[gpui_kit::test]
async fn several_organizations_are_read_and_imported_at_once(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let store = HostStore::empty().with_secrets(secrets.clone());
    let (handle, workspace) = open_workspace_with_store(cx, store);
    let other = Fetched {
        nodes: vec![OrgNode {
            id: "node-2".into(),
            path: "测试/华南".into(),
        }],
        assets: vec![AssetRow {
            nodes: vec!["node-2".into()],
            ..asset("asset-3", "api-01", "10.0.2.1", "Ubuntu")
        }],
    };
    let stored = FakeBastion::stored();
    let mut details = stored.details.clone();
    details.push((
        "asset-3".into(),
        Ok(AssetRow {
            accounts: vec![account("acc-root", "root")],
            ssh_port: Some(22),
            nodes: vec!["node-2".into()],
            ..asset("asset-3", "api-01", "10.0.2.1", "Ubuntu")
        }),
    ));
    open_wizard(
        cx,
        handle,
        &workspace,
        FakeBastion {
            trees_by_org: vec![("org-2".into(), other)],
            details,
            ..stored
        },
    );
    fill_form(cx, handle);
    in_frame(cx, handle, |window, cx| window.click("jms-connect", cx));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-next").is_some()
    })
    .await;
    // The first organization is ticked; the second is one click away.
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find(("jms-org-item", 0usize)).checked(), Some(true));
        assert_eq!(window.find(("jms-org-item", 1usize)).checked(), Some(false));
    });
    in_frame(cx, handle, |window, cx| {
        window.click(("jms-org-item", 1usize), cx)
    });
    cx.run_until_parked();
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find(("jms-org-item", 1usize)).checked(), Some(true));
    });
    in_frame(cx, handle, |window, cx| window.click("jms-next", cx));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        (0..3usize).all(|ix| window.try_find(("jms-status", ix)).is_some())
    })
    .await;

    let name_row = |window: &gpui_kit::Window, name: &str| {
        (0..3usize)
            .find(|ix| {
                window
                    .find(("jms-name", *ix))
                    .value()
                    .is_some_and(|value| value == name)
            })
            .unwrap_or_else(|| panic!("no row named {name}"))
    };
    in_frame(cx, handle, |window, _| {
        // Both organizations are in the table, each group under its own
        // organization's name.
        let web = name_row(window, "web-01（root）");
        assert_eq!(
            window.find(("jms-group", web)).value(),
            Some("默认组织/生产/华东")
        );
        let api = name_row(window, "api-01");
        assert_eq!(
            window.find(("jms-group", api)).value(),
            Some("生产/测试/华南")
        );
    });

    in_frame(cx, handle, |window, cx| window.click("commit", cx));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        let hosts = store.hosts();
        let names: Vec<&str> = hosts.iter().map(|host| host.name.as_ref()).collect();
        assert_eq!(names.len(), 3, "{names:?}");
        // Both organizations share one saved source, which carries the
        // password that logged in so any host can mint its own token.
        let [server] = store.jumpserver_servers() else {
            panic!("{:?}", store.jumpserver_servers());
        };
        assert_eq!(server.base_url.as_ref(), "https://jms.example.com");
        assert_eq!(
            secrets
                .get(&server.secret())
                .unwrap()
                .as_deref()
                .map(String::as_str),
            Some("the-password")
        );
        for host in hosts {
            let Route::JumpServer(jump) = &host.route else {
                panic!("{:?}", host.route);
            };
            assert_eq!(jump.server, server.id);
            match host.name.as_ref() {
                "web-01（root）" | "db-01" => {
                    assert_eq!(jump.org.as_deref(), Some("org-1"));
                    assert_eq!(
                        store.group_path(host.group.unwrap()),
                        "默认组织 / 生产 / 华东"
                    );
                }
                "api-01" => {
                    assert_eq!(jump.org.as_deref(), Some("org-2"));
                    assert_eq!(store.group_path(host.group.unwrap()), "生产 / 测试 / 华南");
                }
                other => panic!("unexpected host {other}"),
            }
        }
    });
}

/// A source whose assets are all imported but whose secret is gone (an
/// import from before the secret was written into every organization's
/// source) is repaired by reading its organization again: the login's
/// secret is saved even though no row is left to import.
#[gpui_kit::test]
async fn reading_an_organization_again_repairs_its_missing_secret(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let mut store = HostStore::empty().with_secrets(secrets.clone());
    // The source and one of its assets, as a broken import left them.
    let server = HostData::insert_jumpserver_server(
        &mut store,
        shellrs::host::JumpServerServerDraft {
            name: "jms.example.com".into(),
            base_url: "https://jms.example.com".into(),
            auth: JumpServerAuth::Password {
                username: "admin".into(),
            },
            ssh_port: 2222,
        },
    );
    HostData::insert(
        &mut store,
        shellrs::host::HostDraft::new(
            "web-01（root）",
            "10.0.1.1",
            22,
            "root",
            AuthKind::NoPassword,
            None,
        )
        .with_route(Route::JumpServer(
            JumpServerRoute::new(server, "asset-1", "acc-root").with_org("org-1"),
        )),
    );
    assert!(
        secrets
            .get(&store.jumpserver_server(server).unwrap().secret())
            .unwrap()
            .is_none()
    );
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_wizard(cx, handle, &workspace, FakeBastion::stored());
    fill_form(cx, handle);
    // Connect and read, then stop: nothing is imported this time.
    read_rows(cx, handle).await;
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        assert_eq!(store.hosts().len(), 1, "nothing new was imported");
        assert_eq!(
            secrets
                .get(&store.jumpserver_server(server).unwrap().secret())
                .unwrap()
                .as_deref()
                .map(String::as_str),
            Some("the-password"),
            "the read repaired the source's secret"
        );
    });
}

/// A saved source is picked from the form, and the secret saved with it
/// answers the login without typing it again.
#[gpui_kit::test]
async fn a_saved_source_uses_its_saved_secret(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let mut store = HostStore::empty().with_secrets(secrets);
    let server = HostData::insert_jumpserver_server(
        &mut store,
        shellrs::host::JumpServerServerDraft {
            name: "jms.example.com".into(),
            base_url: "https://jms.example.com".into(),
            auth: JumpServerAuth::AccessKey {
                id: "key-id".into(),
            },
            ssh_port: 2222,
        },
    );
    let secret = store.jumpserver_server(server).unwrap().secret();
    HostData::save_secret(&mut store, secret, Some("key-secret".into()));
    for job in HostData::take_secret_jobs(&mut store) {
        HostData::secret_done(&mut store, job.run());
    }
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_wizard(cx, handle, &workspace, FakeBastion::stored());
    in_frame(cx, handle, |window, cx| window.click("jms-source", cx));
    cx.run_until_parked();
    in_frame(cx, handle, |window, cx| {
        window.press("down", cx);
        window.press("down", cx);
        window.press("enter", cx);
    });
    cx.run_until_parked();
    in_frame(cx, handle, |window, _| {
        assert_eq!(
            window.find("jms-url").value(),
            Some("https://jms.example.com")
        );
        assert_eq!(window.find("jms-key-id").value(), Some("key-id"));
    });
    in_frame(cx, handle, |window, cx| window.click("jms-connect", cx));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-next").is_some()
    })
    .await;
}

/// A source saved with an API key can be used with a username and password
/// instead: the login stays editable, the saved key is not reused for it,
/// and the import stores the new login on the same source.
#[gpui_kit::test]
async fn a_saved_sources_login_can_be_switched_to_password(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let mut store = HostStore::empty().with_secrets(secrets.clone());
    let server = HostData::insert_jumpserver_server(
        &mut store,
        shellrs::host::JumpServerServerDraft {
            name: "jms.example.com".into(),
            base_url: "https://jms.example.com".into(),
            auth: JumpServerAuth::AccessKey {
                id: "key-id".into(),
            },
            ssh_port: 2222,
        },
    );
    let secret = store.jumpserver_server(server).unwrap().secret();
    HostData::save_secret(&mut store, secret, Some("key-secret".into()));
    for job in HostData::take_secret_jobs(&mut store) {
        HostData::secret_done(&mut store, job.run());
    }
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_wizard(cx, handle, &workspace, FakeBastion::stored());
    in_frame(cx, handle, |window, cx| window.click("jms-source", cx));
    cx.run_until_parked();
    in_frame(cx, handle, |window, cx| {
        window.press("down", cx);
        window.press("down", cx);
        window.press("enter", cx);
    });
    cx.run_until_parked();
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find("jms-key-id").value(), Some("key-id"));
    });
    // 认证方式: username and password instead of the saved API key. The
    // list opens on its first item, 账号密码.
    in_frame(cx, handle, |window, cx| window.click("jms-auth", cx));
    cx.run_until_parked();
    in_frame(cx, handle, |window, cx| window.press("enter", cx));
    cx.run_until_parked();
    in_frame(cx, handle, |window, cx| {
        window.click("jms-user", cx);
        window.press("secondary-a", cx);
        window.input("admin", cx);
        window.click("jms-connect", cx);
    });
    // The saved API key secret does not answer for the password login: the
    // secret has to be typed.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-error").is_some()
    })
    .await;
    in_frame(cx, handle, |window, _| {
        assert!(
            window
                .find("jms-error")
                .label()
                .is_some_and(|error| error.contains("请输入密码")),
            "the secret is asked for again"
        );
    });
    in_frame(cx, handle, |window, cx| {
        window.click("jms-password", cx);
        window.input("the-password", cx);
        window.click("jms-connect", cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-next").is_some()
    })
    .await;
    in_frame(cx, handle, |window, cx| window.click("jms-next", cx));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find(("jms-status", 0usize)).is_some()
    })
    .await;
    cx.run_until_parked();
    in_frame(cx, handle, |window, cx| window.click("commit", cx));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        let servers = store.jumpserver_servers();
        assert_eq!(servers.len(), 1);
        let server = &servers[0];
        assert!(matches!(
            &server.auth,
            JumpServerAuth::Password { username } if username.as_ref() == "admin"
        ));
        assert_eq!(
            secrets
                .get(&server.secret())
                .unwrap()
                .as_deref()
                .map(String::as_str),
            Some("the-password")
        );
        let host = &store.hosts()[0];
        let Route::JumpServer(jump) = &host.route else {
            panic!("{:?}", host.route);
        };
        assert_eq!(jump.server, server.id);
        assert_eq!(jump.org.as_deref(), Some("org-1"));
    });
}

/// A host imported through the bastion whose asset or organization is no
/// longer offered is not touched by a later import, and the table says how
/// many such hosts there are.
#[gpui_kit::test]
async fn hosts_gone_from_the_bastion_are_reported_and_left_alone(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let mut store = HostStore::empty().with_secrets(secrets);
    let server = HostData::insert_jumpserver_server(
        &mut store,
        shellrs::host::JumpServerServerDraft {
            name: "jms.example.com".into(),
            base_url: "https://jms.example.com".into(),
            auth: JumpServerAuth::Password {
                username: "admin".into(),
            },
            ssh_port: 2222,
        },
    );
    for (name, asset, org) in [
        ("gone-01", "asset-gone", "org-1"),
        ("old-org-01", "asset-1", "org-gone"),
    ] {
        HostData::insert(
            &mut store,
            shellrs::host::HostDraft::new(name, "10.0.1.9", 22, "root", AuthKind::NoPassword, None)
                .with_route(Route::JumpServer(
                    JumpServerRoute::new(server, asset, "acc-root").with_org(org),
                )),
        );
    }
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_wizard(cx, handle, &workspace, FakeBastion::stored());
    fill_form(cx, handle);
    read_rows(cx, handle).await;
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-error").is_some()
    })
    .await;
    in_frame(cx, handle, |window, _| {
        assert!(
            window
                .find("jms-error")
                .label()
                .is_some_and(|error| error.contains("2 台已导入的主机")),
            "the table says how many imported hosts are gone"
        );
    });
    workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        let names: Vec<&str> = store
            .hosts()
            .iter()
            .map(|host| host.name.as_ref())
            .collect();
        assert_eq!(names, ["gone-01", "old-org-01"], "nothing was removed");
    });
}

/// An asset the bastion has disabled is not offered, and is counted above
/// the table: it cannot be entered, so importing it would only fail on the
/// first double-click.
#[gpui_kit::test]
async fn a_disabled_asset_is_not_offered_for_import(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let store = HostStore::empty().with_secrets(secrets);
    let (handle, workspace) = open_workspace_with_store(cx, store);
    let stored = FakeBastion::stored();
    let mut details = stored.details.clone();
    details.retain(|(id, _)| id != "asset-2");
    details.push((
        "asset-2".into(),
        Ok(AssetRow {
            accounts: vec![account("acc-root", "root")],
            ssh_port: Some(2222),
            is_active: false,
            ..asset("asset-2", "db-01", "10.0.1.2", "Ubuntu")
        }),
    ));
    open_wizard(cx, handle, &workspace, FakeBastion { details, ..stored });
    fill_form(cx, handle);
    read_rows(cx, handle).await;
    // The summary is written when the whole read is over: wait for it, so
    // the disabled asset's detail has landed before the rows are read.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-error").is_some()
    })
    .await;

    in_frame(cx, handle, |window, _| {
        let names: Vec<String> = (0..3usize)
            .filter_map(|ix| window.try_find(("jms-name", ix)))
            .filter_map(|element| element.value().map(str::to_string))
            .collect();
        assert!(
            names.iter().all(|name| name.starts_with("web-01")),
            "db-01 is disabled: {names:?}"
        );
        assert!(
            window
                .find("jms-error")
                .label()
                .is_some_and(|error| error.contains("已禁用")),
            "the table says a disabled asset was left out"
        );
    });

    in_frame(cx, handle, |window, cx| window.click("commit", cx));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        let names: Vec<&str> = store
            .hosts()
            .iter()
            .map(|host| host.name.as_ref())
            .collect();
        assert_eq!(names, ["web-01（root）"]);
    });
}

/// What a slow bastion looks like: the tree is in, the table shows every
/// asset, and the accounts come one asset at a time. What has come can be
/// imported before the rest is.
#[gpui_kit::test]
async fn what_has_been_read_can_be_imported_before_the_rest_is(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let store = HostStore::empty().with_secrets(secrets);
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_wizard(
        cx,
        handle,
        &workspace,
        FakeBastion {
            // One account read; the second asset waits, and so does the end
            // of the read.
            details: vec![(
                "asset-2".into(),
                Ok(AssetRow {
                    accounts: vec![account("acc-root", "root")],
                    ssh_port: Some(2222),
                    ..asset("asset-2", "db-01", "10.0.1.2", "Ubuntu")
                }),
            )],
            hold: true,
            ..FakeBastion::stored()
        },
    );
    fill_form(cx, handle);
    read_rows(cx, handle).await;

    in_frame(cx, handle, |window, _| {
        // db-01's accounts are in; web-01's are still being read, and the
        // table says so rather than keeping a loading page.
        assert_eq!(window.find(("jms-status", 0usize)).label(), Some("新主机"));
        assert_eq!(window.find(("jms-status", 1usize)).label(), Some("读取中…"));
        assert!(window.try_find("jms-status-line").is_some());
        assert_eq!(window.find(("jms-select", 0usize)).checked(), Some(true));
    });

    // The import takes what is there: one host, while the rest is read.
    in_frame(cx, handle, |window, cx| window.click("commit", cx));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        let names: Vec<&str> = store
            .hosts()
            .iter()
            .map(|host| host.name.as_ref())
            .collect();
        assert_eq!(names, ["db-01"], "only what was read is imported");
    });
}

/// An organization the account has nothing in: the table says so, and
/// offers the organization step again, instead of a spinner for good.
#[gpui_kit::test]
async fn an_empty_organization_says_so(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let store = HostStore::empty().with_secrets(secrets);
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_wizard(
        cx,
        handle,
        &workspace,
        FakeBastion {
            orgs: vec![OrgChoice {
                id: "org-1".into(),
                name: "默认组织".into(),
            }],
            tree: Fetched::default(),
            trees_by_org: Vec::new(),
            details: Vec::new(),
            hold: false,
        },
    );
    fill_form(cx, handle);
    in_frame(cx, handle, |window, cx| window.click("jms-connect", cx));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-empty").is_some()
    })
    .await;
    in_frame(cx, handle, |window, _| {
        assert!(
            window.try_find("jms-progress").is_none(),
            "no spinner when nothing was read"
        );
        assert!(
            window.try_find("jms-pick-org").is_some(),
            "another organization can be chosen"
        );
    });
    in_frame(cx, handle, |window, cx| window.click("jms-pick-org", cx));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-org").is_some()
    })
    .await;
}

/// What the read was doing is on offer: a slow bastion or a failed request
/// can be told apart without a log file.
#[gpui_kit::test]
async fn the_requests_of_a_read_can_be_shown(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let store = HostStore::empty().with_secrets(secrets);
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_wizard(cx, handle, &workspace, FakeBastion::stored());
    fill_form(cx, handle);
    read_rows(cx, handle).await;
    in_frame(cx, handle, |window, cx| window.click("jms-requests", cx));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-requests-detail").is_some()
    })
    .await;
}

#[gpui_kit::test]
async fn the_menu_entry_opens_the_wizard_reading_the_real_api(cx: &mut TestAppContext) {
    // The action goes to the production wizard; nothing is read here, so
    // the form is what shows.
    let (handle, workspace) = open_workspace(cx);
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(ImportJumpServer), cx)
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-url").is_some()
    })
    .await;
    let _ = &workspace;
}

/// The production fetcher, on the executor the wizard runs it on: what
/// 「连接」 does with the real `ApiFetch`. It must get as far as failing to
/// connect — a panic here (an HTTP client with no runtime of its own, say)
/// is what would crash the app.
#[gpui_kit::test]
async fn connecting_with_the_real_api_fails_to_reach_the_host_rather_than_panicking(
    cx: &mut TestAppContext,
) {
    let (handle, workspace) = open_workspace(cx);
    in_frame(cx, handle, |window, cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_jumpserver_import(
                std::sync::Arc::new(shellrs::jumpserver::ApiFetch),
                window,
                cx,
            )
        });
    });
    in_frame(cx, handle, |window, cx| {
        for (field, text) in [
            // Nothing listens on this port: the call fails, it does not panic.
            ("jms-url", "http://127.0.0.1:1"),
            ("jms-user", "admin"),
            ("jms-password", "admin"),
        ] {
            window.click(field, cx);
            window.input(text, cx);
        }
        window.click("jms-connect", cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(10), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-error").is_some()
    })
    .await;
}

/// Open the sync dialog with the fake bastion reading it.
fn open_sync(
    cx: &mut TestAppContext,
    handle: WindowHandle<Root>,
    workspace: &Entity<Workspace>,
    fetcher: FakeBastion,
) {
    let workspace = workspace.clone();
    in_frame(cx, handle, |window, cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_jumpserver_sync(std::sync::Arc::new(fetcher), window, cx)
        });
    });
}

/// Save a source's secret into the in-memory keychain, running the job the
/// store would run.
fn save_test_secret(store: &mut HostStore, server: shellrs::host::JumpServerServerId, value: &str) {
    let secret = store.jumpserver_server(server).unwrap().secret();
    HostData::save_secret(store, secret, Some(value.into()));
    for job in HostData::take_secret_jobs(store) {
        HostData::secret_done(store, job.run());
    }
}

fn saved_source(
    store: &mut HostStore,
    name: &str,
    auth: JumpServerAuth,
    secret: Option<&str>,
) -> shellrs::host::JumpServerServerId {
    let server = HostData::insert_jumpserver_server(
        store,
        shellrs::host::JumpServerServerDraft {
            name: name.into(),
            base_url: "https://jms.example.com".into(),
            auth,
            ssh_port: 2222,
        },
    );
    if let Some(secret) = secret {
        save_test_secret(store, server, secret);
    }
    server
}

#[allow(clippy::too_many_arguments)]
fn routed_host(
    store: &mut HostStore,
    server: shellrs::host::JumpServerServerId,
    name: &str,
    address: &str,
    port: u16,
    user: &str,
    asset: &str,
    account: &str,
    org: &str,
) -> shellrs::host::HostId {
    HostData::insert(
        store,
        shellrs::host::HostDraft::new(name, address, port, user, AuthKind::NoPassword, None)
            .with_route(Route::JumpServer(
                JumpServerRoute::new(server, asset, account).with_org(org),
            )),
    )
}

#[gpui_kit::test]
async fn the_sync_tab_waits_for_a_saved_bastion(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let store = HostStore::empty().with_secrets(secrets);
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_wizard(cx, handle, &workspace, FakeBastion::stored());
    in_frame(cx, handle, |window, cx| {
        assert_eq!(
            window.within("jms-tabs").find(0usize).label(),
            Some("导入主机")
        );
        assert_eq!(
            window.within("jms-tabs").find(1usize).label(),
            Some("同步主机")
        );
        // No saved bastion: the sync tab does nothing.
        window.within("jms-tabs").click(1usize, cx);
    });
    cx.run_until_parked();
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("jms-url").is_some());
        assert!(window.try_find("jms-sync-choose").is_none());
    });
}

#[gpui_kit::test]
async fn the_import_dialog_switches_to_sync_for_a_saved_bastion(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let mut store = HostStore::empty().with_secrets(secrets);
    saved_source(
        &mut store,
        "jms.example.com",
        JumpServerAuth::Password {
            username: "admin".into(),
        },
        Some("the-password"),
    );
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_wizard(cx, handle, &workspace, FakeBastion::stored());
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("jms-url").is_some());
        assert!(window.try_find("jms-sync-summary").is_none());
    });
    in_frame(cx, handle, |window, cx| {
        window.within("jms-tabs").click(1usize, cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-sync-summary").is_some()
    })
    .await;
    in_frame(cx, handle, |window, cx| window.click("jms-sync-commit", cx));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        assert!(!store.hosts().is_empty());
    });
}

#[gpui_kit::test]
async fn syncing_adds_updates_and_removes_hosts(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let mut store = HostStore::empty().with_secrets(secrets);
    let server = saved_source(
        &mut store,
        "jms.example.com",
        JumpServerAuth::Password {
            username: "admin".into(),
        },
        Some("the-password"),
    );
    // One host to update (its asset changed), one unchanged, and two whose
    // asset or organization is gone.
    routed_host(
        &mut store, server, "my-web", "10.9.9.9", 2222, "olduser", "asset-1", "acc-root", "org-1",
    );
    let keep = routed_host(
        &mut store,
        server,
        "web-deploy",
        "10.0.1.1",
        22,
        "deploy",
        "asset-1",
        "acc-deploy",
        "org-1",
    );
    HostData::set_host_os(&mut store, keep, Some(HostOs::CentOs));
    routed_host(
        &mut store,
        server,
        "gone-host",
        "10.0.1.8",
        22,
        "root",
        "asset-gone",
        "acc-root",
        "org-1",
    );
    routed_host(
        &mut store,
        server,
        "old-org-host",
        "10.0.1.7",
        22,
        "root",
        "asset-1",
        "acc-root",
        "org-old",
    );

    let stored = FakeBastion::stored();
    let mut details = stored.details.clone();
    details.push((
        "asset-3".into(),
        Ok(AssetRow {
            accounts: vec![account("acc-root", "root")],
            ssh_port: Some(22),
            nodes: vec!["node-2".into()],
            ..asset("asset-3", "api-01", "10.0.2.1", "Ubuntu")
        }),
    ));
    let fetcher = FakeBastion {
        trees_by_org: vec![(
            "org-2".into(),
            Fetched {
                nodes: vec![OrgNode {
                    id: "node-2".into(),
                    path: "测试/华南".into(),
                }],
                assets: vec![AssetRow {
                    nodes: vec!["node-2".into()],
                    ..asset("asset-3", "api-01", "10.0.2.1", "Ubuntu")
                }],
            },
        )],
        details,
        ..stored
    };
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_sync(cx, handle, &workspace, fetcher);
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-sync-summary").is_some()
    })
    .await;
    in_frame(cx, handle, |window, _| {
        let summary = window.find("jms-sync-summary");
        let summary = summary.label().unwrap_or_default();
        assert!(summary.contains("新增 2"), "{summary}");
        assert!(summary.contains("更新 1"), "{summary}");
        assert!(summary.contains("移除 2"), "{summary}");
    });
    in_frame(cx, handle, |window, cx| window.click("jms-sync-commit", cx));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        let mut names: Vec<&str> = store
            .hosts()
            .iter()
            .map(|host| host.name.as_ref())
            .collect();
        names.sort();
        assert_eq!(names, ["api-01", "db-01", "my-web", "web-deploy"]);
        for host in store.hosts() {
            let Route::JumpServer(jump) = &host.route else {
                panic!("{:?}", host.route);
            };
            assert_eq!(jump.server, server);
            match host.name.as_ref() {
                "my-web" => {
                    assert_eq!(host.address.as_ref(), "10.0.1.1");
                    assert_eq!(host.port, 22);
                    assert_eq!(host.user.as_ref(), "root");
                    assert_eq!(jump.org.as_deref(), Some("org-1"));
                    assert_eq!(host.group, None, "the group the user chose stays");
                }
                "web-deploy" => {
                    assert_eq!(jump.org.as_deref(), Some("org-1"));
                    assert_eq!(host.address.as_ref(), "10.0.1.1");
                }
                "db-01" => {
                    assert_eq!(jump.org.as_deref(), Some("org-1"));
                    assert_eq!(
                        store.group_path(host.group.unwrap()),
                        "默认组织 / 生产 / 华东"
                    );
                    assert_eq!(host.os, Some(HostOs::Ubuntu));
                    assert_eq!(host.port, 2222);
                }
                "api-01" => {
                    assert_eq!(jump.org.as_deref(), Some("org-2"));
                    assert_eq!(store.group_path(host.group.unwrap()), "生产 / 测试 / 华南");
                    assert_eq!(host.os, Some(HostOs::Ubuntu));
                }
                other => panic!("unexpected host {other}"),
            }
        }
    });
}

#[gpui_kit::test]
async fn syncing_keeps_the_system_the_probe_found(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let mut store = HostStore::empty().with_secrets(secrets);
    let server = saved_source(
        &mut store,
        "jms.example.com",
        JumpServerAuth::Password {
            username: "admin".into(),
        },
        Some("the-password"),
    );
    let id = routed_host(
        &mut store, server, "web-01", "10.0.1.1", 22, "root", "asset-1", "acc-root", "org-1",
    );
    // The first connection probed the distribution; the bastion's platform
    // only says Linux, which matches it and is no change.
    HostData::set_host_os(&mut store, id, Some(HostOs::Alpine));
    let linux = asset("asset-1", "web-01", "10.0.1.1", "Linux");
    let stored = FakeBastion::stored();
    let mut details = stored.details.clone();
    details[0] = (
        "asset-1".into(),
        Ok(AssetRow {
            accounts: vec![account("acc-root", "root")],
            ssh_port: Some(22),
            ..linux.clone()
        }),
    );
    let fetcher = FakeBastion {
        orgs: vec![OrgChoice {
            id: "org-1".into(),
            name: "默认组织".into(),
        }],
        tree: Fetched {
            nodes: vec![OrgNode {
                id: "node-1".into(),
                path: "生产/华东".into(),
            }],
            assets: vec![linux],
        },
        details,
        ..stored
    };
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_sync(cx, handle, &workspace, fetcher);
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-sync-summary").is_some()
    })
    .await;
    in_frame(cx, handle, |window, _| {
        let summary = window.find("jms-sync-summary");
        let summary = summary.label().unwrap_or_default();
        assert!(summary.contains("没有需要变更"), "{summary}");
    });
    workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        assert_eq!(store.host(id).unwrap().os, Some(HostOs::Alpine));
    });
}

#[gpui_kit::test]
async fn syncing_adds_hosts_named_and_ordered_like_the_web_asset_tree(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let mut store = HostStore::empty().with_secrets(secrets);
    saved_source(
        &mut store,
        "jms.example.com",
        JumpServerAuth::Password {
            username: "admin".into(),
        },
        Some("the-password"),
    );
    // The API's asset order is not the web tree's: the tree sorts assets by
    // name, case-insensitively and with numeric runs by value.
    let assets = vec![
        asset("asset-10", "server-10", "10.0.0.10", "Linux"),
        asset("asset-b", "Beta", "10.0.0.2", "Linux"),
        asset("asset-2", "server-2", "10.0.0.2", "Linux"),
        asset("asset-a", "alpha", "10.0.0.1", "Linux"),
    ];
    let details = assets
        .iter()
        .map(|asset| {
            (
                asset.asset_id.clone(),
                Ok(AssetRow {
                    accounts: vec![account("acc-root", "root"), account("acc-deploy", "deploy")],
                    ssh_port: Some(22),
                    ..asset.clone()
                }),
            )
        })
        .collect();
    let fetcher = FakeBastion {
        orgs: vec![OrgChoice {
            id: "org-1".into(),
            name: "默认组织".into(),
        }],
        tree: Fetched {
            nodes: vec![OrgNode {
                id: "node-1".into(),
                path: "生产/华东".into(),
            }],
            assets,
        },
        details,
        ..FakeBastion::stored()
    };
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_sync(cx, handle, &workspace, fetcher);
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-sync-summary").is_some()
    })
    .await;
    in_frame(cx, handle, |window, cx| window.click("jms-sync-commit", cx));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        let names: Vec<&str> = store
            .hosts_in_tree_order()
            .iter()
            .map(|host| host.name.as_ref())
            .collect();
        // Asset names, without the account suffix the import wizard adds to
        // tell its rows apart, in the web asset tree's order.
        assert_eq!(names, ["alpha", "Beta", "server-2", "server-10"]);
    });
}

#[gpui_kit::test]
async fn syncing_lets_the_user_pick_one_of_several_sources(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let mut store = HostStore::empty().with_secrets(secrets);
    saved_source(
        &mut store,
        "jms-one",
        JumpServerAuth::Password {
            username: "admin".into(),
        },
        Some("the-password"),
    );
    saved_source(
        &mut store,
        "jms-two",
        JumpServerAuth::Password {
            username: "admin".into(),
        },
        Some("the-password"),
    );
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_sync(cx, handle, &workspace, FakeBastion::stored());
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find(("jms-sync-source", 0usize)).is_some());
        assert!(window.try_find(("jms-sync-source", 1usize)).is_some());
        assert!(window.try_find("jms-sync-summary").is_none());
    });
    in_frame(cx, handle, |window, cx| {
        window.click(("jms-sync-source", 0usize), cx)
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-sync-summary").is_some()
    })
    .await;
}

#[gpui_kit::test]
async fn syncing_without_a_saved_secret_says_so(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let mut store = HostStore::empty().with_secrets(secrets);
    saved_source(
        &mut store,
        "jms.example.com",
        JumpServerAuth::Password {
            username: "admin".into(),
        },
        None,
    );
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_sync(cx, handle, &workspace, FakeBastion::stored());
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-sync-error").is_some()
    })
    .await;
    in_frame(cx, handle, |window, _| {
        assert!(
            window
                .find("jms-sync-error")
                .label()
                .is_some_and(|error| error.contains("不可用")),
            "the missing secret is named"
        );
    });
}

#[gpui_kit::test]
async fn syncing_leaves_hosts_of_an_unread_asset_alone(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let mut store = HostStore::empty().with_secrets(secrets);
    let server = saved_source(
        &mut store,
        "jms.example.com",
        JumpServerAuth::Password {
            username: "admin".into(),
        },
        Some("the-password"),
    );
    routed_host(
        &mut store, server, "web-01", "10.0.1.1", 22, "root", "asset-1", "acc-root", "org-1",
    );
    let stored = FakeBastion::stored();
    // asset-1's detail never comes, so its host must stay as it is.
    let mut fetcher = FakeBastion {
        orgs: vec![OrgChoice {
            id: "org-1".into(),
            name: "默认组织".into(),
        }],
        // org-2 is not listed, so a host in it is not read either.
        ..stored
    };
    fetcher.details.retain(|(id, _)| id != "asset-1");
    let (handle, workspace) = open_workspace_with_store(cx, store);
    open_sync(cx, handle, &workspace, fetcher);
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-sync-summary").is_some()
    })
    .await;
    in_frame(cx, handle, |window, _| {
        let summary = window.find("jms-sync-summary");
        let summary = summary.label().unwrap_or_default();
        assert!(summary.contains("新增 1"), "{summary}");
        assert!(summary.contains("更新 0"), "{summary}");
        assert!(summary.contains("移除 0"), "{summary}");
        let unread = window.find("jms-sync-unread");
        assert!(
            unread.label().is_some_and(|note| note.contains("1 台主机")),
            "the unread host is named"
        );
    });
    in_frame(cx, handle, |window, cx| window.click("jms-sync-commit", cx));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        let names: Vec<&str> = store
            .hosts()
            .iter()
            .map(|host| host.name.as_ref())
            .collect();
        assert!(names.contains(&"web-01"), "{names:?}");
        assert!(names.contains(&"db-01"), "{names:?}");
        assert_eq!(names.len(), 2);
    });
}

/// A real bastion, given in `SHELLRS_TEST_JMS_URL` / `_USER` /
/// `_PASSWORD` (a normal account that may connect to at least one asset):
/// the wizard's own read, as 「连接」 and 「导入」 drive it, with the
/// production fetcher. Skipped unless the first variable is set; run with
/// `-- --include-ignored`.
#[gpui_kit::test]
#[ignore = "needs SHELLRS_TEST_JMS_URL, SHELLRS_TEST_JMS_USER and SHELLRS_TEST_JMS_PASSWORD"]
async fn a_real_bastion_imports_through_the_wizards_own_read(cx: &mut TestAppContext) {
    let Ok(url) = std::env::var("SHELLRS_TEST_JMS_URL") else {
        return;
    };
    let user = std::env::var("SHELLRS_TEST_JMS_USER").unwrap_or_else(|_| "admin".into());
    let password = std::env::var("SHELLRS_TEST_JMS_PASSWORD").unwrap_or_else(|_| "ChangeMe".into());
    let secrets = Arc::new(InMemorySecretStore::default());
    let store = HostStore::empty().with_secrets(secrets.clone());
    let (handle, workspace) = open_workspace_with_store(cx, store);
    in_frame(cx, handle, |window, cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_jumpserver_import(
                std::sync::Arc::new(shellrs::jumpserver::ApiFetch),
                window,
                cx,
            )
        });
    });
    in_frame(cx, handle, |window, cx| {
        for (field, text) in [
            ("jms-url", url.as_str()),
            ("jms-user", user.as_str()),
            ("jms-password", password.as_str()),
        ] {
            window.click(field, cx);
            window.input(text, cx);
        }
        window.click("jms-connect", cx);
    });
    // Either the organization step (several organizations) or the first
    // row, as soon as the tree is in.
    cx.wait_for(handle.into(), Duration::from_secs(60), |window, cx| {
        window.render_frame(cx);
        window.try_find("jms-next").is_some()
            || window.try_find(("jms-status", 0usize)).is_some()
            || window.try_find("jms-empty").is_some()
            || window.try_find("jms-error").is_some()
    })
    .await;
    in_frame(cx, handle, |window, _| {
        assert!(
            window.try_find("jms-error").is_none(),
            "the bastion refused the read"
        );
        assert!(
            window.try_find("jms-empty").is_none(),
            "the account sees no asset at all"
        );
    });
    if in_frame(cx, handle, |window, _| {
        window.try_find("jms-next").is_some()
    }) {
        in_frame(cx, handle, |window, cx| window.click("jms-next", cx));
    }
    // Every asset's accounts read: the status line goes when they are in.
    cx.wait_for(handle.into(), Duration::from_secs(300), |window, cx| {
        window.render_frame(cx);
        window.try_find(("jms-status", 0usize)).is_some()
            && window.try_find("jms-status-line").is_none()
    })
    .await;
    in_frame(cx, handle, |window, cx| window.click("commit", cx));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        let imported: Vec<_> = store
            .hosts()
            .iter()
            .filter(|host| matches!(host.route, Route::JumpServer(_)))
            .collect();
        assert!(!imported.is_empty(), "nothing imported");
        let [server] = store.jumpserver_servers() else {
            panic!("{:?}", store.jumpserver_servers());
        };
        assert_eq!(server.base_url.as_ref(), url.trim());
        assert!(secrets.get(&server.secret()).unwrap().is_some());
    });
}
