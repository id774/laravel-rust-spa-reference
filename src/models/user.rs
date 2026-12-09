// user.rs: Account model, roles, and the session guard's user provider.
//
// Description:
// Maps the users table and implements the authentication traits directly,
// because the accounts have no remember token. The provider finds only accounts
// whose demo marker matches the configured mode, so a demo account can't sign
// in to a deployment and a deployment account can't sign in to the demo.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::auth::{Authenticatable, UserProvider};
use laravel::container::singleton;
use laravel::db;
use laravel::hash::PasswordHash;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

/// The role of an account.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Role {
    Requester,
    Approver,
    Administrator,
}

impl Role {
    /// The role name used in the database and transmitted to the client.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Requester => "REQUESTER",
            Self::Approver => "APPROVER",
            Self::Administrator => "ADMINISTRATOR",
        }
    }

    /// Parse an exact stored name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "REQUESTER" => Some(Self::Requester),
            "APPROVER" => Some(Self::Approver),
            "ADMINISTRATOR" => Some(Self::Administrator),
            _ => None,
        }
    }
}

/// An account, as the session guard and the business operations read it.
#[derive(Clone, db::FromRow)]
pub struct User {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub password: PasswordHash,
    pub role: Role,
    pub is_demo: bool,
}

impl std::fmt::Debug for User {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("User")
            .field("id", &self.id)
            .field("role", &self.role)
            .field("is_demo", &self.is_demo)
            .finish_non_exhaustive()
    }
}

impl Authenticatable for User {
    type Id = i64;

    fn auth_id(&self) -> i64 {
        self.id
    }

    fn auth_password(&self) -> Option<&PasswordHash> {
        Some(&self.password)
    }

    fn remember_token(&self) -> Option<&str> {
        None
    }
}

/// The user provider of the session guard.
#[derive(Clone, Copy, Debug)]
pub struct Users {
    demo: bool,
}

#[singleton]
async fn users() -> laravel::Result<Users> {
    let mode = crate::config::settings()?.mode;

    Ok(Users {
        demo: mode.is_demo(),
    })
}

impl UserProvider for Users {
    type User = User;

    async fn find(&self, id: &i64) -> laravel::Result<Option<User>> {
        let demo = self.demo;
        db::query!(
            "SELECT id, email, name, password, role, is_demo FROM users
             WHERE id = {id} AND is_demo = {demo}"
        )
        .select_one_as()
        .await
    }

    async fn find_for_login(&self, email: &str) -> laravel::Result<Option<User>> {
        let demo = self.demo;
        db::query!(
            "SELECT id, email, name, password, role, is_demo FROM users
             WHERE email = {email} AND is_demo = {demo}"
        )
        .select_one_as()
        .await
    }

    async fn update_password(&self, user: &User, password: &PasswordHash) -> laravel::Result<()> {
        let id = user.id;
        db::query!(
            "UPDATE users SET password = {password}, updated_at = clock_timestamp()
             WHERE id = {id}"
        )
        .update()
        .await?;
        Ok(())
    }

    async fn update_remember_token(&self, _user: &User, _token: &str) -> laravel::Result<()> {
        Ok(())
    }
}
