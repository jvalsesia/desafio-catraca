use chrono::{DateTime, Utc};
use domain::ticket::{
    CardLast4, PaymentAttempt, PaymentDecision, PaymentOutcome, TicketError, TicketId,
};

/// The columns every attempt read selects, in this row's field order.
pub(super) const COLUMNS: &str =
    "ticket_id, card_last4, decision, due_at, applied_at, outcome, created_at";

#[derive(Debug, sqlx::FromRow)]
pub(crate) struct PaymentAttemptRow {
    ticket_id: String,
    card_last4: String,
    decision: String,
    due_at: DateTime<Utc>,
    applied_at: Option<DateTime<Utc>>,
    outcome: Option<String>,
    created_at: DateTime<Utc>,
}

impl TryFrom<PaymentAttemptRow> for PaymentAttempt {
    type Error = TicketError;

    fn try_from(row: PaymentAttemptRow) -> Result<Self, Self::Error> {
        let outcome = row
            .outcome
            .as_deref()
            .map(PaymentOutcome::create)
            .transpose()?;
        Ok(Self::restore(
            TicketId::from_trusted(row.ticket_id),
            CardLast4::from_trusted(row.card_last4),
            PaymentDecision::create(&row.decision)?,
            row.due_at,
            row.applied_at,
            outcome,
            row.created_at,
        ))
    }
}
