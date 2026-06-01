//! Exercise-ID filtering helpers for DIS PDU admission.

use anyhow::Context;

/// Validate and convert configured exercise ID to DIS header width.
pub fn configured_exercise_id_u8(configured_exercise_id: u16) -> anyhow::Result<u8> {
    u8::try_from(configured_exercise_id).with_context(|| {
        format!(
            "invalid dis.exercise_id={configured_exercise_id} (must be in 0..=255 to match DIS header)"
        )
    })
}

/// Return whether a received PDU exercise ID should be accepted.
#[must_use]
pub const fn exercise_matches(configured_exercise_id: u8, received_exercise_id: u8) -> bool {
    configured_exercise_id == received_exercise_id
}
