//! Accounting invariant for escrowed primary sales.
//!
//! When an event opts into escrow, every primary sale adds the organizer's
//! share to both the event's `escrow_balance` and the contract-wide
//! `OutstandingEscrow` bucket for the event's payment token. Refunds reduce
//! both by the escrowed amount, and `release_escrow` zeroes both while paying
//! the organizer. The two counters must agree with each other — and with the
//! tokens the contract actually holds — after every single step.

use super::*;

const EVENT_ID: u64 = 1;
const PRICE: i128 = 1_000;
const FEE_BPS: u32 = 250;
const RELEASE_LEDGER: u32 = 500;

fn outstanding_escrow(env: &Env, contract: &Address, token: &Address) -> i128 {
    env.as_contract(contract, || {
        env.storage()
            .instance()
            .get::<_, i128>(&DataKey::OutstandingEscrow(token.clone()))
            .unwrap_or(0)
    })
}

/// Asserts that `Event.escrow_balance`, the contract-wide `OutstandingEscrow`
/// bucket and the contract's actual token balance are all equal to `expected`.
fn assert_escrow_consistent(
    env: &Env,
    client: &TicketingContractClient,
    token: &TokenClient,
    expected: i128,
) {
    let event = client.get_event(&EVENT_ID);
    let outstanding = outstanding_escrow(env, &client.address, &token.address);
    let held = token.balance(&client.address);

    assert_eq!(
        event.escrow_balance, outstanding,
        "event.escrow_balance must equal OutstandingEscrow"
    );
    assert_eq!(
        event.escrow_balance, expected,
        "event.escrow_balance must equal the expected escrowed total"
    );
    assert_eq!(
        outstanding, expected,
        "OutstandingEscrow must equal the expected escrowed total"
    );
    assert_eq!(
        held, expected,
        "contract token balance must match escrowed accounting"
    );
}

fn escrow_event_params(env: &Env) -> EventParams {
    EventParams {
        name: String::from_str(env, "Escrow Accounting"),
        category: String::from_str(env, "concert"),
        max_resale_multiplier_bps: 12_000,
        royalty_bps: 500,
        starts_at: 10_000,
        transfer_freeze_seconds: 100,
        resale_cutoff_seconds: 200,
        max_per_wallet: None,
        refund_window_seconds: Some(5_000),
        presale_starts_at: None,
        presale_ends_at: None,
    }
}

#[test]
fn escrow_balance_tracks_outstanding_escrow_across_purchases_refunds_and_release() {
    let (env, client, token, token_asset, admin, organizer) = setup();

    env.ledger().set_timestamp(1_000);
    env.ledger().set_sequence_number(100);
    client.create_event_with_options(
        &organizer,
        &EVENT_ID,
        &escrow_event_params(&env),
        &None,
        &None,
    );
    client.enable_escrow(&organizer, &EVENT_ID, &RELEASE_LEDGER);
    // 2.5% platform fee paid to the admin; escrow holds only the organizer's
    // share (975 per 1_000 ticket).
    client.set_platform_fee(&admin, &FEE_BPS, &FEE_BPS, &admin);
    client.set_tier_price(&organizer, &EVENT_ID, &String::from_str(&env, "GA"), &PRICE);

    let fee = PRICE * FEE_BPS as i128 / BPS_DENOMINATOR as i128;
    let proceeds = PRICE - fee;
    assert_eq!(fee, 25);
    assert_eq!(proceeds, 975);

    assert_escrow_consistent(&env, &client, &token, 0);

    // Four buyers each purchase one primary ticket. The escrow totals are
    // checked after every purchase.
    let seats = ["1", "2", "3", "4"];
    let mut buyers = Vec::new(&env);
    let mut ticket_ids = Vec::new(&env);
    for (index, seat) in seats.iter().enumerate() {
        let buyer = Address::generate(&env);
        token_asset.mint(&buyer, &PRICE);
        let ticket_id = client.purchase_primary(
            &buyer,
            &EVENT_ID,
            &String::from_str(&env, "GA"),
            &String::from_str(&env, seat),
            &PRICE,
        );
        buyers.push_back(buyer);
        ticket_ids.push_back(ticket_id);
        assert_escrow_consistent(&env, &client, &token, proceeds * (index as i128 + 1));
    }

    // The admin holds the fees for all four sales, and the organizer holds
    // nothing yet because the proceeds are escrowed.
    assert_eq!(token.balance(&admin), fee * 4);
    assert_eq!(token.balance(&organizer), 0);

    // Refund the first two tickets. Each refund takes the escrowed share out
    // of escrow and claws the fee back from the admin, so the buyer is made
    // whole and the accounting invariants still hold after each refund.
    let first_buyer = buyers.get(0).unwrap();
    let first_ticket = ticket_ids.get(0).unwrap();
    client.refund_primary(&first_buyer, &first_ticket);
    assert_escrow_consistent(&env, &client, &token, proceeds * 3);
    assert_eq!(token.balance(&first_buyer), PRICE);

    let second_buyer = buyers.get(1).unwrap();
    let second_ticket = ticket_ids.get(1).unwrap();
    client.refund_primary(&second_buyer, &second_ticket);
    assert_escrow_consistent(&env, &client, &token, proceeds * 2);
    assert_eq!(token.balance(&second_buyer), PRICE);

    // Two refunds clawed back the fee from the admin's four fee payments.
    assert_eq!(token.balance(&admin), fee * 2);
    assert_eq!(token.balance(&organizer), 0);

    // Release the remaining escrow once the event has ended. All escrow
    // accounting must drop to zero and the organizer receives the remainder.
    env.ledger().set_sequence_number(RELEASE_LEDGER);
    let event_before_release = client.get_event(&EVENT_ID);
    assert_eq!(event_before_release.escrow_balance, proceeds * 2);
    client.release_escrow(&organizer, &EVENT_ID);
    assert_escrow_consistent(&env, &client, &token, 0);
    assert_eq!(token.balance(&organizer), proceeds * 2);
    assert_eq!(token.balance(&client.address), 0);

    // A second release is a no-op and must not disturb the accounting.
    client.release_escrow(&organizer, &EVENT_ID);
    assert_escrow_consistent(&env, &client, &token, 0);
    assert_eq!(token.balance(&organizer), proceeds * 2);
}
