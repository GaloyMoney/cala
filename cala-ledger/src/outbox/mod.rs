mod payload;
mod publisher;

pub use payload::*;
pub use publisher::OutboxPublisher;

#[derive(Debug, obix::MailboxTables)]
#[obix(tbl_prefix = "cala")]
pub struct CalaMailboxTables;

pub type ObixOutbox = obix::Outbox<OutboxEventPayload, CalaMailboxTables>;
