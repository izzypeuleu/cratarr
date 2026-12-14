//! The app as incoming's functions read it (`incoming_host::IncomingHost`).

use std::sync::Arc;

use anyhow::Result;

use super::App;
use cratarr_incoming::{app::incoming_host::Asked, app::incoming_host::IncomingHost};

impl IncomingHost for App {
    fn library(&self) -> &Arc<cratarr_base::app::library::Library> {
        &self.library
    }

    fn collection(&self) -> &Arc<cratarr_base::app::collection::CollectionService> {
        &self.collection
    }

    fn incoming(&self) -> &Arc<cratarr_incoming::app::incoming::IncomingService> {
        &self.incoming
    }

    fn journal(&self) -> &Arc<cratarr_store::journal::Journal> {
        &self.journal
    }

    fn soulseek(&self) -> &Arc<cratarr_requests::app::soulseek::Soulseek> {
        &self.soulseek
    }

    fn bulk_queue(&self) -> &Arc<cratarr_incoming::app::track_intake::BulkQueue> {
        &self.bulk_queue
    }

    fn served(&self) -> &Option<Arc<cratarr_served::serve::Serve>> {
        &self.served
    }

    fn request_fetcher(&self) -> Option<Box<dyn cratarr_gate::ports::Fetcher>> {
        cratarr_requests::app::requests::fetcher(self)
    }

    fn add_fetched(self: Arc<Self>, fetch: String, also: Option<cratarr_store::intake::Also>, acting: cratarr_core::serve::who::Acting, by: cratarr_core::run::job::Builder) -> Asked<'static, Result<cratarr_base::app::file_runs_base::Status>> {
        // Asked by the bulk intake's own loop, as the account that queued it (A4); its round's `Job` builds the album.
        Box::pin(async move { cratarr_requests::app::track_fetch::add_with(&self, &fetch, also, &acting, by).await })
    }
}
