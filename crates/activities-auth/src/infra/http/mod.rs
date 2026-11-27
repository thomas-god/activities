use activities_core::domain::shared::UserId;
use derive_more::Constructor;

use crate::domain::api_key::{APIKeyId, APIPermission};

pub mod api_key_auth;
pub mod auth_info;
pub mod cookie;
pub mod handlers;
pub mod rate_limit;

pub use api_key_auth::{ApiKeyAuthState, api_key_auth_middleware};
pub use auth_info::add_auth_router;
pub use cookie::{CookieConfig, build_removal_cookie};

#[derive(Debug, Clone, Constructor)]
pub struct AuthenticatedUser(UserId);

impl AuthenticatedUser {
    pub fn user(&self) -> &UserId {
        &self.0
    }
}

/// Identity of the API key that authenticated the request.
#[derive(Debug, Clone, Constructor)]
pub struct AuthenticatedApiKey {
    id: APIKeyId,
    permission: APIPermission,
}

impl AuthenticatedApiKey {
    pub fn id(&self) -> &APIKeyId {
        &self.id
    }

    pub fn permission(&self) -> &APIPermission {
        &self.permission
    }
}

#[derive(Debug, Clone, Constructor)]
pub struct AuthenticatedSession(crate::domain::HashedSessionToken);

impl AuthenticatedSession {
    pub fn hash(&self) -> &crate::domain::HashedSessionToken {
        &self.0
    }
}

/// Marker inserted on a response by a handler that has already revoked the current session. The
/// cookie middleware must then not append a freshly rotated session cookie, which would override
/// the handler's session-cookie removal with a cookie pointing at a deleted session.
#[derive(Debug, Clone, Copy)]
pub struct SessionRevoked;
