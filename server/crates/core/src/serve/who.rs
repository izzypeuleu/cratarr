//! Who a request is for (decision 0051, several users): the account signed in, whether it is an administrator, and how
//! far the way it came in may go. The access check (`access::require`) puts it in the request; who acts (`Acting`) is handed by
//! name to everything that reads an account (SCENARIOS-S3 A2), never read from the task. The task carries only the log's asker.

use std::future::Future;

/// How far a request may go: a sign-in goes everywhere its account may; an API key reads, or reads and controls the
/// players, as it was made to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Full,
    Control,
    Read,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Who {
    pub user: String,
    pub admin: bool,
    pub scope: Scope,
    /// Whether the request came from the home network (`serve::proxy::at_home`): another user's shared device is
    /// theirs to use from there only (`app::playon`).
    pub home: bool,
}

/// Who acts (0.19, SCENARIOS-S3 A1): an account, or Cratarr's own work; never missing, so no reader works out what none means.
/// Handed by name to what reads it (A2), never read from the task. While signing in is off, the access check makes it the owner's
/// account, there alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Acting {
    /// A request's account: signed in, or by a key.
    Account { account: cratarr_domain::ids::AccountId, admin: bool, scope: Scope, home: bool },
    /// Cratarr's own work (a pass, a schedule, a job, a signed link), named where it starts. What each reader gives it is said at
    /// that reader's `match` (A3: the players, every one; an account's own data, none).
    Cratarr,
}

impl Acting {
    /// The account whose own data this reads (its plays, stars, crates): none for Cratarr's own work, which has none.
    pub fn account(&self) -> Option<&cratarr_domain::ids::AccountId> {
        match self {
            Acting::Account { account, .. } => Some(account),
            Acting::Cratarr => None,
        }
    }

    /// The account a request's `Who` acts as.
    pub fn of(who: &Who) -> Self {
        Acting::Account { account: cratarr_domain::ids::AccountId::from_raw(who.user.clone()), admin: who.admin, scope: who.scope, home: who.home }
    }
}

/// Who asked, as the log names them (SCENARIOS-LOG): never a secret. The access check (`access::require`) names it around each
/// request and on its answer (an extension, for the request layer outside it); a job begun in the request is begun by it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Asker {
    /// An account's name, "key <name>", or "not signed in".
    pub who: String,
    /// What asked: a sign-in's device ("Firefox on Windows"), a key's name, else the client's address.
    pub device: String,
}

/// Who asks when no one is signed in: the log's word.
pub const NOT_SIGNED_IN: &str = "not signed in";

tokio::task_local! {
    static ASKER: Asker;
}

/// Runs `f` with the request's asker named.
pub async fn asked_by<F: Future>(asker: Asker, f: F) -> F::Output {
    ASKER.scope(asker, f).await
}

/// Who asked the running request; `None` outside one.
pub fn asker() -> Option<Asker> {
    ASKER.try_with(Clone::clone).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A1 (red first): who acts is an account or Cratarr itself, never none; Cratarr's own work reads no account's own data.
    #[test]
    fn who_acts_is_an_account_or_cratarr() {
        let bo = Who { user: "bo".into(), admin: false, scope: Scope::Control, home: false };
        let acting = Acting::of(&bo);
        assert_eq!(acting.account().map(|a| a.as_str()), Some("bo"));
        assert!(matches!(acting, Acting::Account { admin: false, scope: Scope::Control, home: false, .. }));
        assert_eq!(Acting::Cratarr.account(), None, "Cratarr's own work: no account's data");
    }
}
