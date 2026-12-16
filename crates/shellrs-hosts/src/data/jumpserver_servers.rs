//! The JumpServer sources' part of `HostData`: written through like the
//! credentials, their secret in the keychain, and the route a host behind
//! one takes looked up here.

use crate::login::JumpServerLogin;
use crate::{JumpServerRoute, PublicId};

use super::{Change, HostData, edited_after};
use crate::{JumpServerServer, JumpServerServerDraft, JumpServerServerId};

impl HostData {
    /// Every JumpServer source, in list order.
    pub fn jumpserver_servers(&self) -> &[JumpServerServer] {
        &self.jumpserver_servers
    }

    pub fn jumpserver_server(&self, id: JumpServerServerId) -> Option<&JumpServerServer> {
        self.jumpserver_servers
            .iter()
            .find(|server| server.id == id)
    }

    /// The bastion login of a route through one: the source looked up,
    /// with its address, organization and authentication. `None` names a
    /// source that has been deleted, or one whose address is not a URL
    /// with a host in it; the connection then fails saying the way is
    /// gone.
    pub fn jumpserver_login(&self, route: &JumpServerRoute) -> Option<JumpServerLogin> {
        let server = self.jumpserver_server(route.server)?;
        // The store's source kind is this core's; the login's is the SSH
        // core's, which a connection reads.
        let auth = match &server.auth {
            crate::JumpServerAuth::Password { username } => shellrs_ssh::JumpServerAuth::Password {
                username: username.to_string(),
            },
            crate::JumpServerAuth::AccessKey { id } => {
                shellrs_ssh::JumpServerAuth::AccessKey { id: id.to_string() }
            }
        };
        Some(JumpServerLogin {
            base_url: server.base_url.to_string(),
            host: server.ssh_host()?,
            terminal_port: server.ssh_port,
            org: route.org.as_ref().map(|org| org.to_string()),
            asset: route.asset.to_string(),
            account: route.account.to_string(),
            // The SFTP tab's login is built the same way and marks this
            // itself (see the app's SFTP transport).
            sftp: false,
            auth,
            secret: server.secret(),
        })
    }

    /// How many saved hosts are entered through `id`: what deleting it
    /// would leave without a way in.
    pub fn jumpserver_server_users(&self, id: JumpServerServerId) -> usize {
        self.hosts
            .iter()
            .chain(&self.temporary)
            .filter(|host| {
                matches!(
                    &host.route,
                    crate::Route::JumpServer(JumpServerRoute { server, .. }) if *server == id
                )
            })
            .count()
    }

    /// Add a source at the end of the list. Its secret is saved apart with
    /// [`Self::save_secret`] under [`JumpServerServer::secret`].
    pub fn insert_jumpserver_server(&mut self, draft: JumpServerServerDraft) -> JumpServerServerId {
        let sort_order = self
            .jumpserver_servers
            .iter()
            .map(|server| server.sort_order)
            .max()
            .unwrap_or(-1)
            + 1;
        let id = JumpServerServerId(self.next_jumpserver_server_id);
        self.next_jumpserver_server_id += 1;
        let mut server = JumpServerServer::new(id, draft);
        server.keychain_id = PublicId::generate_unused(|candidate| {
            self.jumpserver_servers
                .iter()
                .any(|server| &server.keychain_id == candidate)
        });
        server.sort_order = sort_order;
        server.edited_ms = edited_after(0);
        self.persist(Change::NewJumpServerServer, |db| {
            db.insert_jumpserver_server(&server)
        });
        self.jumpserver_servers.push(server);
        self.changed();
        id
    }

    /// Replace the editable fields of a source. Its secret stays, and so
    /// do the hosts entered through it.
    pub fn update_jumpserver_server(
        &mut self,
        id: JumpServerServerId,
        draft: JumpServerServerDraft,
    ) -> bool {
        let Some(server) = self
            .jumpserver_servers
            .iter_mut()
            .find(|server| server.id == id)
        else {
            return false;
        };
        let keychain_id = server.keychain_id.clone();
        let sort_order = server.sort_order;
        let edited_ms = server.edited_ms;
        *server = JumpServerServer::new(id, draft);
        server.keychain_id = keychain_id;
        server.sort_order = sort_order;
        server.edited_ms = edited_after(edited_ms);
        let server = server.clone();
        self.persist(Change::SaveJumpServerServer, |db| {
            db.update_jumpserver_server(&server)
        });
        self.changed();
        true
    }

    /// Delete a source nothing is entered through any more, and its secret
    /// with it. The database refuses a delete of a source hosts still
    /// name; the wizard and the caller count them first with
    /// [`Self::jumpserver_server_users`].
    pub fn remove_jumpserver_server(&mut self, id: JumpServerServerId) -> bool {
        let Some(index) = self
            .jumpserver_servers
            .iter()
            .position(|server| server.id == id)
        else {
            return false;
        };
        let server = self.jumpserver_servers.remove(index);
        self.persist(Change::DeleteJumpServerServer, |db| {
            db.remove_jumpserver_server(id)
        });
        self.save_secret(server.secret(), None);
        self.changed();
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::secrets::InMemorySecretStore;
    use crate::secrets::SecretStore as _;
    use crate::{
        AuthKind, HostData, HostDatabase, HostDraft, JumpServerAuth, JumpServerRoute,
        JumpServerServerDraft, Route, login::LoginRoute,
    };
    use std::sync::Arc;

    fn draft() -> JumpServerServerDraft {
        JumpServerServerDraft {
            name: "堡垒机".into(),
            base_url: "https://jms.example.com".into(),
            auth: JumpServerAuth::AccessKey {
                id: "key-id".into(),
            },
            ssh_port: 2222,
        }
    }

    #[test]
    fn a_source_is_written_through_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shellrs.db");
        let mut data = HostData::load(HostDatabase::open(&path).unwrap()).unwrap();
        let id = data.insert_jumpserver_server(draft());
        let keychain_id = data.jumpserver_server(id).unwrap().keychain_id.clone();

        let again = HostData::load(HostDatabase::open(&path).unwrap()).unwrap();
        let server = again.jumpserver_server(id).unwrap();
        assert_eq!(server.name.as_ref(), "堡垒机");
        assert_eq!(server.ssh_port, 2222);
        assert_eq!(server.keychain_id.as_str(), keychain_id.as_str());
        assert_eq!(server.ssh_host().as_deref(), Some("jms.example.com"));
        assert_eq!(
            server.secret().account(),
            format!("jumpserver:{keychain_id}")
        );
    }

    #[test]
    fn a_host_behind_a_source_builds_its_bastion_login() {
        let mut data = HostData::empty();
        let id = data.insert_jumpserver_server(draft());
        let host = data.insert_unnotified(HostDraft::new(
            "web",
            "10.0.0.9",
            22,
            "root",
            AuthKind::NoPassword,
            None,
        ));
        let draft = {
            let mut draft = data.host(host).unwrap().draft();
            draft.route =
                Route::JumpServer(JumpServerRoute::new(id, "asset-1", "acc-1").with_org("org-1"));
            draft
        };
        data.update_unnotified(host, draft);
        let login = data.login_of(data.host(host).unwrap());
        let LoginRoute::JumpServer(crate::login::JumpServerAccess::Bastion(jump)) = &login.route
        else {
            panic!("{:?}", login.route);
        };
        assert_eq!(jump.base_url, "https://jms.example.com");
        assert_eq!(jump.host, "jms.example.com");
        assert_eq!(jump.terminal_port, 2222);
        assert_eq!(jump.org.as_deref(), Some("org-1"));
        assert_eq!(jump.asset, "asset-1");
        assert_eq!(jump.account, "acc-1");
        assert!(!jump.sftp);
        let shellrs_ssh::JumpServerAuth::AccessKey { id: key_id } = &jump.auth else {
            panic!("{:?}", jump.auth);
        };
        assert_eq!(key_id.as_str(), "key-id");

        // A way through a deleted source is no way: the login says so, and
        // the hosts behind it keep their route rather than going direct.
        assert!(data.remove_jumpserver_server(id));
        let login = data.login_of(data.host(host).unwrap());
        assert_eq!(
            login.route,
            LoginRoute::JumpServer(crate::login::JumpServerAccess::SourceGone)
        );
    }

    #[test]
    fn a_route_counts_as_its_sources_user() {
        let mut data = HostData::empty();
        let id = data.insert_jumpserver_server(draft());
        assert_eq!(data.jumpserver_server_users(id), 0);
        let host = data.insert_unnotified(HostDraft::new(
            "web",
            "10.0.0.9",
            22,
            "root",
            AuthKind::NoPassword,
            None,
        ));
        let mut draft = data.host(host).unwrap().draft();
        draft.route = Route::JumpServer(JumpServerRoute::new(id, "asset-1", "acc-1"));
        data.update_unnotified(host, draft);
        assert_eq!(data.jumpserver_server_users(id), 1);
    }

    #[test]
    fn a_sources_keychain_ids_never_collide() {
        let mut data = HostData::empty();
        let one = data.insert_jumpserver_server(draft());
        let two = data.insert_jumpserver_server(draft());
        let one_id = data.jumpserver_server(one).unwrap().keychain_id.clone();
        let two_id = data.jumpserver_server(two).unwrap().keychain_id.clone();
        assert_ne!(one_id, two_id);
    }

    #[test]
    fn deleting_a_source_deletes_its_secret() {
        let secrets = Arc::new(InMemorySecretStore::default());
        let mut data = HostData::empty().with_secrets(secrets.clone());
        let id = data.insert_jumpserver_server(draft());
        let secret = data.jumpserver_server(id).unwrap().secret();
        data.save_secret(secret.clone(), Some("the-secret".into()));
        for job in data.take_secret_jobs() {
            let outcome = job.run();
            data.secret_done(outcome);
        }
        assert_eq!(
            secrets.get(&secret).unwrap().as_deref().map(String::as_str),
            Some("the-secret")
        );

        assert!(data.remove_jumpserver_server(id));
        let jobs = data.take_secret_jobs();
        assert_eq!(jobs.len(), 1);
        for job in jobs {
            let outcome = job.run();
            data.secret_done(outcome);
        }
        assert_eq!(secrets.get(&secret).unwrap(), None);
        assert!(data.jumpserver_servers().is_empty());
    }
}
