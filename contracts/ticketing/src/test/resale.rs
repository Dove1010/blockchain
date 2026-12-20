use super::*;
use proptest::prelude::*;

proptest! {
    #[test]
    fn resale_royalty_and_seller_split_always_sum_to_price(
        royalty_bps in 0u32..=10_000u32,
        price in 0i128..=10_000_000i128,
    ) {
        let royalty = price * royalty_bps as i128 / 10_000;
        let seller_amount = price - royalty;

        prop_assert!(royalty <= price);
        prop_assert_eq!(royalty + seller_amount, price);
    }
}

#[test]
fn resale_listing_rejects_prices_above_cap() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1); // cap is 120% of face value
    let buyer = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "unassigned"),
        &1_000i128,
    );

    let too_high = client.try_list_for_resale(&buyer, &ticket_id, &1_201i128, &None);
    assert_eq!(too_high, Err(Ok(Error::ResalePriceExceedsCap)));

    client.list_for_resale(&buyer, &ticket_id, &1_200i128, &None);
    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.status, TicketStatus::Resale);
    assert_eq!(ticket.resale_price, 1_200);
}

#[test]
fn resale_price_exactly_at_the_face_value_cap_is_allowed() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );

    client.list_for_resale(&buyer, &ticket_id, &1_200i128, &None);
    assert_eq!(
        client.verify_ticket(&ticket_id).status,
        TicketStatus::Resale
    );

    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Resale);
}

#[test]
fn list_for_resale_rejects_a_zero_price() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    let result = client.try_list_for_resale(&buyer, &ticket_id, &0i128, &None);
    assert_eq!(result, Err(Ok(Error::InvalidPrice)));
}

/// #143: `list_for_resale` matches on `ticket.status` before touching the
/// resale cap/floor, and `Used` is one of the two branches (with `Revoked`)
/// that must reject rather than fall through to `_ => {}`. Checked in via
/// `check_in` so the ticket reaches `Used` the same way it does in practice,
/// rather than by writing the status directly.
#[test]
fn list_for_resale_rejects_a_used_ticket() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    client.check_in(&organizer, &ticket_id);
    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Used);

    let result = client.try_list_for_resale(&owner, &ticket_id, &1_100i128, &None);
    assert_eq!(result, Err(Ok(Error::AlreadyUsed)));
    // Rejected before any resale state was written.
    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.status, TicketStatus::Used);
    assert_eq!(ticket.resale_price, 0);
}

#[test]
fn list_for_resale_rejects_a_non_owner() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let not_owner = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    let result = client.try_list_for_resale(&not_owner, &ticket_id, &1_100i128, &None);
    assert_eq!(result, Err(Ok(Error::NotOwner)));
}

#[test]
fn cancel_resale_returns_a_ticket_to_valid() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &seller,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    client.list_for_resale(&seller, &ticket_id, &1_100i128, &None);
    client.cancel_resale(&seller, &ticket_id);

    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.status, TicketStatus::Valid);
    assert_eq!(ticket.resale_price, 0);
}

#[test]
fn cancel_resale_rejects_a_ticket_that_is_not_listed() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    let result = client.try_cancel_resale(&owner, &ticket_id);
    assert_eq!(result, Err(Ok(Error::NotForResale)));
}

#[test]
fn buy_resale_splits_royalty_and_transfers_ownership() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1); // 5% royalty
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);

    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &seller,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "unassigned"),
        &1_000i128,
    );
    client.list_for_resale(&seller, &ticket_id, &1_100i128, &None);

    token_asset.mint(&buyer, &10_000i128);
    client.buy_resale(&buyer, &ticket_id);

    // 5% of 1100 = 55 to organizer, 1045 to seller.
    assert_eq!(token.balance(&organizer), 55);
    assert_eq!(token.balance(&seller), 1_045);
    assert_eq!(token.balance(&buyer), 10_000 - 1_100);

    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.owner, buyer);
    assert_eq!(ticket.status, TicketStatus::Valid);
    assert_eq!(ticket.resale_price, 0);
}

#[test]
fn buy_resale_does_not_increment_tickets_issued() {
    let (env, client, _token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);

    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    let ticket_id = issue_sample_ticket(&env, &client, &organizer, 1, &seller, 1_000);
    let tickets_issued_before_resale = client.get_event(&1).tickets_issued;

    client.list_for_resale(&seller, &ticket_id, &1_100, &None);
    token_asset.mint(&buyer, &1_100);
    client.buy_resale(&buyer, &ticket_id);

    assert_eq!(tickets_issued_before_resale, 1);
    assert_eq!(
        client.get_event(&1).tickets_issued,
        tickets_issued_before_resale
    );
}

#[test]
fn buy_resale_with_zero_royalty_pays_the_seller_in_full() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    client.create_event(
        &organizer,
        &1,
        &EventParams {
            name: String::from_str(&env, "No Royalty Event"),
            category: String::from_str(&env, "concert"),
            max_resale_multiplier_bps: 12_000,
            royalty_bps: 0, // 0% royalty
            starts_at: 10_000,
            transfer_freeze_seconds: 100,
            resale_cutoff_seconds: 200,
            max_per_wallet: None,
            refund_window_seconds: None,
            presale_starts_at: None,
            presale_ends_at: None,
        },
    );
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &seller,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    client.list_for_resale(&seller, &ticket_id, &1_100i128, &None);

    token_asset.mint(&buyer, &10_000i128);
    client.buy_resale(&buyer, &ticket_id);

    assert_eq!(token.balance(&organizer), 0);
    assert_eq!(token.balance(&seller), 1_100);
    assert_eq!(token.balance(&buyer), 10_000 - 1_100);
}

/// Issue #141: a buyer who cannot cover the full price must not buy the
/// listing, and must not move any money.
///
/// `buy_resale` has no balance precheck of its own -- it settles by calling
/// `token::transfer` for the royalty and then for the seller's share -- so
/// affordability is enforced by the asset contract failing the second
/// transfer. That makes settlement a two-step external interaction, and the
/// case worth testing is the partial one: a buyer funded for the royalty but
/// not the price completes the first transfer and fails on the second. If the
/// invocation were not atomic, the organizer would keep a royalty for a
/// purchase that never completed.
///
/// Note on the error: this asserts only that the call fails, not *which* error
/// it reports. An asset-contract failure surfaces as `Error(Contract, #10)`,
/// which the generated client decodes as this contract's own `Error` -- and
/// #10 is `NotForResale`. So an underfunded buyer is currently told the ticket
/// is not for sale, which is a misleading diagnosis for a client to show a
/// user. Pinning that code here would cement it, so this test only pins the
/// invariants that matter; a dedicated error for insufficient funds can be
/// added later without breaking it.
#[test]
fn buy_resale_rejects_a_buyer_who_cannot_afford_the_full_price() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1); // 5% royalty
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);

    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &seller,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "unassigned"),
        &1_000i128,
    );
    client.list_for_resale(&seller, &ticket_id, &1_100i128, &None);

    // 5% of 1_100 is 55: enough for the royalty transfer, far short of 1_100.
    token_asset.mint(&buyer, &55i128);

    assert!(client.try_buy_resale(&buyer, &ticket_id).is_err());

    // The royalty transfer was rolled back rather than left dangling.
    assert_eq!(token.balance(&organizer), 0);
    assert_eq!(token.balance(&seller), 0);
    assert_eq!(token.balance(&buyer), 55);

    // The listing survives the failed attempt, unchanged and still buyable.
    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.owner, seller);
    assert_eq!(ticket.status, TicketStatus::Resale);
    assert_eq!(ticket.resale_price, 1_100);
    assert_eq!(ticket.transfers, 0);

    // A funded buyer can still complete the very same purchase.
    token_asset.mint(&buyer, &1_100i128);
    client.buy_resale(&buyer, &ticket_id);
    assert_eq!(client.get_ticket(&ticket_id).owner, buyer);
    assert_eq!(token.balance(&organizer), 55);
    assert_eq!(token.balance(&seller), 1_045);
    assert_eq!(token.balance(&buyer), 55);
}

/// Issue #141: the shortfall boundary is the full price, not the royalty, so a
/// buyer who is one unit short must be turned away rather than paying a
/// partial amount.
#[test]
fn buy_resale_rejects_a_buyer_who_is_one_unit_short() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);

    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &seller,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "unassigned"),
        &1_000i128,
    );
    client.list_for_resale(&seller, &ticket_id, &1_100i128, &None);

    token_asset.mint(&buyer, &1_099i128);
    assert!(client.try_buy_resale(&buyer, &ticket_id).is_err());
    assert_eq!(token.balance(&seller), 0);
    assert_eq!(token.balance(&organizer), 0);
    assert_eq!(token.balance(&buyer), 1_099);
    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Resale);

    // Exactly the asking price is accepted.
    token_asset.mint(&buyer, &1_100i128);
    client.buy_resale(&buyer, &ticket_id);
    assert_eq!(client.get_ticket(&ticket_id).owner, buyer);
    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Valid);
}

/// Issue #141: a buyer with an empty wallet must be turned away too, with the
/// listing left intact.
#[test]
fn buy_resale_rejects_a_buyer_with_no_balance() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);

    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &seller,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "unassigned"),
        &1_000i128,
    );
    client.list_for_resale(&seller, &ticket_id, &1_100i128, &None);

    assert!(client.try_buy_resale(&buyer, &ticket_id).is_err());

    assert_eq!(token.balance(&organizer), 0);
    assert_eq!(token.balance(&seller), 0);

    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.owner, seller);
    assert_eq!(ticket.status, TicketStatus::Resale);
    assert_eq!(ticket.resale_price, 1_100);
    assert_eq!(ticket.transfers, 0);
}

#[test]
fn buy_resale_rejects_a_ticket_that_is_not_listed() {
    let (env, client, _token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let buyer = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    token_asset.mint(&buyer, &10_000i128);
    let result = client.try_buy_resale(&buyer, &ticket_id);
    assert_eq!(result, Err(Ok(Error::NotForResale)));
}

/// #144: `transfer_ticket`'s status match only rejects `Used`/`Revoked`, so a
/// `Resale`-listed ticket falls through to the happy path — direct transfer
/// (gift, family member) must still work on a listed ticket, and must clear
/// the listing rather than leave a stale resale price on the new owner's
/// ticket. Explicit before/after assertions on every field the transfer
/// touches, so a change that clears the price but forgets `transfers`, or
/// vice versa, fails this test.
#[test]
fn transferring_a_resale_listed_ticket_clears_the_listing_state() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let friend = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &seller,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    client.list_for_resale(&seller, &ticket_id, &1_100i128, &None);
    let listed = client.get_ticket(&ticket_id);
    assert_eq!(listed.status, TicketStatus::Resale);
    assert_eq!(listed.resale_price, 1_100);
    assert_eq!(listed.transfers, 0);

    client.transfer_ticket(&seller, &ticket_id, &friend);

    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.status, TicketStatus::Valid);
    assert_eq!(ticket.resale_price, 0);
    assert_eq!(ticket.owner, friend);
    assert_eq!(ticket.transfers, 1);
}

#[test]
fn resale_listing_invalidates_an_existing_gift_claim() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let recipient = Address::generate(&env);

    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );

    let secret_bytes = Bytes::from_array(&env, &[42u8; 32]);
    let secret_hash = env.crypto().sha256(&secret_bytes).to_bytes();

    client.create_gift_claim(&owner, &ticket_id, &secret_hash, &5_000u64);
    client.list_for_resale(&owner, &ticket_id, &1_100i128, &None);

    let claim_err = client.try_claim_gift(&recipient, &ticket_id, &secret_bytes);
    assert_eq!(claim_err, Err(Ok(Error::GiftClaimNotFound)));
}

#[test]
fn gift_claim_creation_cancels_an_existing_resale_listing() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);

    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );

    client.list_for_resale(&owner, &ticket_id, &1_100i128, &None);

    let secret_bytes = Bytes::from_array(&env, &[42u8; 32]);
    let secret_hash = env.crypto().sha256(&secret_bytes).to_bytes();

    client.create_gift_claim(&owner, &ticket_id, &secret_hash, &5_000u64);

    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.status, TicketStatus::Valid);
    assert_eq!(ticket.resale_price, 0);
}

#[test]
fn resale_listing_and_purchase_close_at_cutoff() {
    let (env, client, _token, token_asset, _admin, organizer) = setup();
    // starts_at = 10_000, resale_cutoff_seconds = 200 -> cutoff at timestamp 9_800
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &seller,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );

    env.ledger().set_timestamp(9_799);
    client.list_for_resale(&seller, &ticket_id, &1_100i128, &None);

    env.ledger().set_timestamp(9_800);
    token_asset.mint(&buyer, &10_000i128);
    let buy_err = client.try_buy_resale(&buyer, &ticket_id);
    assert_eq!(buy_err, Err(Ok(Error::ResaleClosed)));
}

#[test]
fn cancel_resale_rejects_after_the_cutoff_boundary() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &seller,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );

    env.ledger().set_timestamp(9_799);
    client.list_for_resale(&seller, &ticket_id, &1_100i128, &None);

    env.ledger().set_timestamp(9_800);
    let cancel_err = client.try_cancel_resale(&seller, &ticket_id);
    assert_eq!(cancel_err, Err(Ok(Error::ResaleClosed)));
}

#[test]
fn resale_is_closed_from_the_start_when_cutoff_exceeds_event_start() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    client.create_event(
        &organizer,
        &2,
        &EventParams {
            name: String::from_str(&env, "Huge cutoff event"),
            category: String::from_str(&env, "concert"),
            max_resale_multiplier_bps: 12_000,
            royalty_bps: 500,
            starts_at: 10_000,
            transfer_freeze_seconds: 100,
            resale_cutoff_seconds: u64::MAX,
            max_per_wallet: None,
            refund_window_seconds: None,
            presale_starts_at: None,
            presale_ends_at: None,
        },
    );
    let seller = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &2,
        &seller,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );

    let list_err = client.try_list_for_resale(&seller, &ticket_id, &1_100i128, &None);
    assert_eq!(list_err, Err(Ok(Error::ResaleClosed)));
}

#[test]
fn list_for_resale_after_cancel_succeeds_and_allows_purchase() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);

    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);

    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &seller,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "unassigned"),
        &1_000i128,
    );

    // Initial listing
    client.list_for_resale(&seller, &ticket_id, &1_100i128, &None);
    let ticket_listed = client.get_ticket(&ticket_id);
    assert_eq!(ticket_listed.status, TicketStatus::Resale);
    assert_eq!(ticket_listed.resale_price, 1_100i128);

    // Cancel resale
    client.cancel_resale(&seller, &ticket_id);
    let ticket_cancelled = client.get_ticket(&ticket_id);
    assert_eq!(ticket_cancelled.status, TicketStatus::Valid);
    assert_eq!(ticket_cancelled.resale_price, 0i128);

    // Re-list for resale with updated price
    client.list_for_resale(&seller, &ticket_id, &1_150i128, &None);
    let ticket_relisted = client.get_ticket(&ticket_id);
    assert_eq!(ticket_relisted.status, TicketStatus::Resale);
    assert_eq!(ticket_relisted.resale_price, 1_150i128);

    // Purchase by buyer
    token_asset.mint(&buyer, &10_000i128);
    client.buy_resale(&buyer, &ticket_id);

    let ticket_bought = client.get_ticket(&ticket_id);
    assert_eq!(ticket_bought.owner, buyer);
    assert_eq!(ticket_bought.status, TicketStatus::Valid);
    assert_eq!(ticket_bought.resale_price, 0i128);

    // 5% of 1150 = 57 to organizer, 1093 to seller
    assert_eq!(token.balance(&organizer), 57);
    assert_eq!(token.balance(&seller), 1093);
    assert_eq!(token.balance(&buyer), 10_000 - 1150);
}

#[test]
fn very_large_prices_near_i128_limits() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);

    // Test that an original_price close to i128::MAX/2 will panic or overflow on multiplier
    // Just document the outcome.
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &(i128::MAX / 2),
    );

    // Soroban handles overflow by trapping or returning error.
    // We expect a host trap (panic) or an error, just need to assert it if possible.
    // Or just a normal large price that doesn't overflow.
    let price = i128::MAX / 10;
    // this shouldn't overflow the multiplier if we are careful,
    // max_resale_multiplier_bps = 12000 (120%).
    // i128::MAX / 10 * 12000 is still < i128::MAX, so it's fine.

    // We'll just verify the test runs for large prices.
    let _ = client.try_list_for_resale(&owner, &ticket_id, &price, &None);
}

#[test]
fn buy_resale_where_seller_is_organizer() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);

    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &organizer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1000i128,
    );

    client.list_for_resale(&organizer, &ticket_id, &1100i128, &None);
    token_asset.mint(&buyer, &10000i128);

    client.buy_resale(&buyer, &ticket_id);

    // 5% of 1100 = 55 (royalty), 1045 to seller (organizer).
    // Total to organizer should be 1100.
    assert_eq!(token.balance(&organizer), 1100);
}

#[test]
fn consecutive_resales_of_same_ticket() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller1 = Address::generate(&env);
    let buyer1 = Address::generate(&env);
    let buyer2 = Address::generate(&env);

    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &seller1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1000i128,
    );

    client.list_for_resale(&seller1, &ticket_id, &1100i128, &None);
    token_asset.mint(&buyer1, &10000i128);
    client.buy_resale(&buyer1, &ticket_id);

    let ticket1 = client.get_ticket(&ticket_id);
    assert_eq!(ticket1.owner, buyer1);
    assert_eq!(ticket1.resale_price, 0);

    // Second resale
    client.list_for_resale(&buyer1, &ticket_id, &1200i128, &None);
    token_asset.mint(&buyer2, &10000i128);
    client.buy_resale(&buyer2, &ticket_id);

    let ticket2 = client.get_ticket(&ticket_id);
    assert_eq!(ticket2.owner, buyer2);
    assert_eq!(ticket2.resale_price, 0);
}

#[test]
fn cancel_resale_by_non_owner() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let non_owner = Address::generate(&env);

    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1000i128,
    );

    client.list_for_resale(&owner, &ticket_id, &1100i128, &None);
    let result = client.try_cancel_resale(&non_owner, &ticket_id);
    assert_eq!(result, Err(Ok(Error::NotOwner)));
}

/// Issue #140: When `original_price * max_resale_multiplier_bps` is not evenly
/// divisible by 10_000, integer division truncates toward zero (rounds down).
/// Verify boundary: `cap` is accepted, while `cap + 1` is rejected.
#[test]
fn resale_cap_boundary_with_rounding_truncates_down() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();

    // Test cases with odd prices / bps where product % 10_000 != 0:
    // (event_id, original_price, max_resale_multiplier_bps, expected_cap)
    let cases = [
        (10u64, 101i128, 11_000u32, 111i128), // 101 * 1.10 = 111.1 -> 111
        (20u64, 1_001i128, 12_000u32, 1_201i128), // 1001 * 1.20 = 1201.2 -> 1201
        (30u64, 333i128, 12_500u32, 416i128), // 333 * 1.25 = 416.25 -> 416
        (40u64, 99i128, 13_333u32, 131i128),  // 99 * 1.3333 = 131.9967 -> 131
        (50u64, 7i128, 12_000u32, 8i128),     // 7 * 1.20 = 8.4 -> 8
    ];

    for (event_id, original_price, multiplier_bps, expected_cap) in cases {
        assert_ne!(
            (original_price * multiplier_bps as i128) % 10_000,
            0,
            "test case must have non-zero remainder"
        );
        assert_eq!(
            original_price * multiplier_bps as i128 / 10_000,
            expected_cap
        );

        make_custom_event(
            &env,
            &client,
            &organizer,
            event_id,
            "Rounding Event",
            "concert",
            multiplier_bps,
            500,
            10_000,
        );

        let owner = Address::generate(&env);
        let ticket_id = client.issue_ticket(
            &organizer,
            &event_id,
            &owner,
            &String::from_str(&env, "GA"),
            &String::from_str(&env, "1"),
            &original_price,
        );

        // Cap + 1 must be rejected
        let too_high = client.try_list_for_resale(&owner, &ticket_id, &(expected_cap + 1), &None);
        assert_eq!(too_high, Err(Ok(Error::ResalePriceExceedsCap)));

        // Exactly at truncated cap must succeed
        client.list_for_resale(&owner, &ticket_id, &expected_cap, &None);
        let ticket = client.get_ticket(&ticket_id);
        assert_eq!(ticket.status, TicketStatus::Resale);
        assert_eq!(ticket.resale_price, expected_cap);
    }
}

/// Issue #371: `create_gift_claim` on a ticket that is currently listed for
/// resale must atomically clear the listing — `status` returns to `Valid` and
/// `resale_price` returns to 0 — before the claim is stored.
#[test]
fn create_gift_claim_on_resale_ticket_returns_status_to_valid_and_clears_price() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);

    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "unassigned"),
        &1_000i128,
    );

    // List the ticket so it enters Resale status with a non-zero price.
    client.list_for_resale(&owner, &ticket_id, &1_100i128, &None);
    let listed = client.get_ticket(&ticket_id);
    assert_eq!(listed.status, TicketStatus::Resale);
    assert_eq!(listed.resale_price, 1_100);

    // Creating a gift claim must cancel the listing before storing the claim.
    let secret_bytes = Bytes::from_array(&env, &[7u8; 32]);
    let secret_hash = env.crypto().sha256(&secret_bytes).to_bytes();
    client.create_gift_claim(&owner, &ticket_id, &secret_hash, &5_000u64);

    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(
        ticket.status,
        TicketStatus::Valid,
        "status must return to Valid after create_gift_claim on a listed ticket"
    );
    assert_eq!(
        ticket.resale_price, 0,
        "resale_price must be cleared after create_gift_claim on a listed ticket"
    );
}

/// Issue #374: `buy_resale` settles using `payment_token_for_event`, so when
/// a per-event payment token is configured the royalty and seller proceeds
/// must be denominated in that token, not the contract-wide token.
#[test]
fn buy_resale_settles_in_per_event_payment_token() {
    let (env, client, default_token, _default_token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1); // 5% royalty, 120% cap

    // Deploy a second token and configure it as the per-event payment token.
    let event_token_admin = Address::generate(&env);
    let event_token_contract = env.register_stellar_asset_contract_v2(event_token_admin);
    let event_token = TokenClient::new(&env, &event_token_contract.address());
    let event_token_asset = StellarAssetClient::new(&env, &event_token_contract.address());

    client.set_event_payment_token(&organizer, &1, &Some(event_token_contract.address()));

    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Issue the ticket (off-chain settlement — no on-chain token movement at issuance).
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &seller,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "unassigned"),
        &1_000i128,
    );

    // List for resale at a price within the 120% cap.
    client.list_for_resale(&seller, &ticket_id, &1_100i128, &None);

    // Fund the buyer with the per-event token and execute the resale.
    event_token_asset.mint(&buyer, &10_000i128);
    client.buy_resale(&buyer, &ticket_id);

    // 5% of 1_100 = 55 royalty to organizer, 1_045 to seller — all in the
    // per-event token.
    assert_eq!(
        event_token.balance(&organizer),
        55,
        "organizer royalty must be paid in the per-event token"
    );
    assert_eq!(
        event_token.balance(&seller),
        1_045,
        "seller proceeds must be paid in the per-event token"
    );
    assert_eq!(
        event_token.balance(&buyer),
        10_000 - 1_100,
        "buyer must pay using the per-event token"
    );

    // The contract-wide token must be untouched.
    assert_eq!(
        default_token.balance(&organizer),
        0,
        "default token must not be touched during a per-event-token resale"
    );
    assert_eq!(
        default_token.balance(&seller),
        0,
        "default token must not be touched during a per-event-token resale"
    );

    // Ownership must have transferred.
    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.owner, buyer);
    assert_eq!(ticket.status, TicketStatus::Valid);
    assert_eq!(ticket.resale_price, 0);
}

#[test]
fn test_get_resale_price_cap() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);

    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "A1"),
        &1_000i128,
    );

    // Event 1 has max_resale_multiplier_bps = 12000 (120%).
    // 1000 * 12000 / 10000 = 1200.
    let cap = client.get_resale_price_cap(&ticket_id);
    assert_eq!(cap, 1_200i128);

    // Error on nonexistent ticket
    assert_eq!(
        client.try_get_resale_price_cap(&999),
        Err(Ok(Error::TicketNotFound))
    );
}

#[test]
fn test_quote_resale() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);

    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &seller,
        &String::from_str(&env, "VIP"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );

    // Cannot quote resale for a ticket not listed for resale
    assert_eq!(
        client.try_quote_resale(&ticket_id),
        Err(Ok(Error::NotForResale))
    );

    // List for resale at 1100
    client.list_for_resale(&seller, &ticket_id, &1_100i128, &None);

    // Quote resale matches buy_resale math:
    // price = 1100
    // royalty = 1100 * 500 / 10000 = 55
    // seller_amount = 1100 - 55 = 1045
    let (price, royalty, seller_amount) = client.quote_resale(&ticket_id);
    assert_eq!(price, 1_100i128);
    assert_eq!(royalty, 55i128);
    assert_eq!(seller_amount, 1_045i128);

    // Buy resale and verify actual settlement amounts match the quote exactly
    token_asset.mint(&buyer, &10_000i128);
    client.buy_resale(&buyer, &ticket_id);

    assert_eq!(token.balance(&organizer), royalty);
    assert_eq!(token.balance(&seller), seller_amount);
}

#[test]
fn test_math_overflow_in_resale_cap_and_royalty() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);

    // Mint a ticket with price near i128::MAX such that original_price * 12000 overflows
    let huge_price = i128::MAX / 2; // (i128::MAX / 2) * 12000 overflows i128
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &huge_price,
    );

    // get_resale_price_cap must return MathOverflow error
    assert_eq!(
        client.try_get_resale_price_cap(&ticket_id),
        Err(Ok(Error::MathOverflow))
    );

    // list_for_resale must return MathOverflow error
    assert_eq!(
        client.try_list_for_resale(&owner, &ticket_id, &100i128, &None),
        Err(Ok(Error::MathOverflow))
    );
}

#[test]
fn test_ticket_issued_event_fields() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let tier = String::from_str(&env, "FrontRow");
    let seat = String::from_str(&env, "A12");

    let ticket_id = client.issue_ticket(&organizer, &1, &owner, &tier, &seat, &2_500i128);
    assert_eq!(ticket_id, 0);

    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.owner, owner);
    assert_eq!(ticket.tier, tier);
}

#[test]
fn list_for_resale_rejects_a_listing_expiry_in_the_past() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let ticket_id = issue_sample_ticket(&env, &client, &organizer, 1, &owner, 1_000);

    assert_eq!(
        client.try_list_for_resale(&owner, &ticket_id, &1_100i128, &Some(0u64)),
        Err(Ok(Error::InvalidExpiry))
    );
}

#[test]
fn an_expired_listing_returns_the_ticket_to_valid() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let ticket_id = issue_sample_ticket(&env, &client, &organizer, 1, &owner, 1_000);
    client.list_for_resale(&owner, &ticket_id, &1_100i128, &Some(5_000u64));
    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Resale);

    env.ledger().set_timestamp(5_000);

    // The listing expires and the ticket returns to Valid on the next read.
    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Valid);
    assert_eq!(client.get_ticket(&ticket_id).resale_price, 0);
    assert_eq!(
        client.try_buy_resale(&owner, &ticket_id),
        Err(Ok(Error::NotForResale))
    );
}

#[test]
fn a_listing_without_an_expiry_does_not_auto_return() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let ticket_id = issue_sample_ticket(&env, &client, &organizer, 1, &owner, 1_000);
    client.list_for_resale(&owner, &ticket_id, &1_100i128, &None);

    env.ledger().set_timestamp(9_000);

    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Resale);
    assert_eq!(client.get_ticket(&ticket_id).resale_price, 1_100);
}

// ── Issue #695: offers left behind when an auction moves the ticket ──────────

/// Offers are made against a listing. Cancelling the listing leaves them
/// escrowed, so the owner must clear them before the ticket can be auctioned;
/// otherwise the auction winner would get the ticket and the offers would be
/// stuck pointing at the old owner.
#[test]
fn start_auction_is_rejected_while_offers_are_escrowed() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    mint_tokens(&token_asset, &buyer, 900);
    let ticket_id = issue_sample_ticket(&env, &client, &organizer, 1, &seller, 1_000);
    client.list_for_resale(&seller, &ticket_id, &1_000, &None);
    client.make_offer(&buyer, &ticket_id, &900);
    client.cancel_resale(&seller, &ticket_id);

    assert_eq!(
        client.try_start_auction(&seller, &ticket_id, &500, &5_000),
        Err(Ok(Error::OffersOutstanding))
    );

    // Rejecting the offer refunds the buyer and unblocks the auction.
    client.cancel_offer(&seller, &ticket_id, &buyer);
    assert_eq!(token.balance(&buyer), 900);
    client.start_auction(&seller, &ticket_id, &500, &5_000);
    assert_eq!(client.get_auction(&ticket_id).seller, seller);
}

/// Once the ticket has left the seller an offer was made to, nobody can accept
/// that offer. Anyone may then cancel it, and the refund goes to the buyer.
#[test]
fn a_stale_offer_can_be_refunded_by_anyone() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let winner = Address::generate(&env);
    let loser = Address::generate(&env);
    let keeper = Address::generate(&env);
    mint_tokens(&token_asset, &winner, 1_000);
    mint_tokens(&token_asset, &loser, 900);
    let ticket_id = issue_sample_ticket(&env, &client, &organizer, 1, &seller, 1_000);
    client.list_for_resale(&seller, &ticket_id, &1_000, &None);
    client.make_offer(&winner, &ticket_id, &1_000);
    client.make_offer(&loser, &ticket_id, &900);

    client.accept_offer(&seller, &ticket_id, &winner);
    assert_eq!(client.owner_of(&ticket_id), winner);
    assert_eq!(token.balance(&loser), 0);

    client.cancel_offer(&keeper, &ticket_id, &loser);
    assert_eq!(token.balance(&loser), 900);
    assert_eq!(token.balance(&keeper), 0);
    assert_eq!(
        client.try_get_offer(&ticket_id, &loser),
        Err(Ok(Error::OfferNotFound))
    );
}

/// A live offer still belongs to its buyer and seller only.
#[test]
fn a_live_offer_cannot_be_cancelled_by_a_third_party() {
    let (env, client, _token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    let stranger = Address::generate(&env);
    mint_tokens(&token_asset, &buyer, 900);
    let ticket_id = issue_sample_ticket(&env, &client, &organizer, 1, &seller, 1_000);
    client.list_for_resale(&seller, &ticket_id, &1_000, &None);
    client.make_offer(&buyer, &ticket_id, &900);

    assert_eq!(
        client.try_cancel_offer(&stranger, &ticket_id, &buyer),
        Err(Ok(Error::NotOwner))
    );
}

// ── Issue #697: resale funds total must never go negative ────────────────────

/// Releasing more than is escrowed for a token aborts instead of recording a
/// negative total that would let later withdrawals exceed deposits.
#[test]
#[should_panic]
fn resale_funds_release_beyond_the_escrowed_total_panics() {
    let (env, client, token, _token_asset, _admin, _organizer) = setup();
    env.as_contract(&client.address, || {
        TicketingContract::adjust_resale_funds(&env, &token.address, 100);
        TicketingContract::adjust_resale_funds(&env, &token.address, -101);
    });
}

/// Balanced credits and debits leave the total at exactly zero.
#[test]
fn resale_funds_return_to_zero_after_matching_release() {
    let (env, client, token, _token_asset, _admin, _organizer) = setup();
    env.as_contract(&client.address, || {
        TicketingContract::adjust_resale_funds(&env, &token.address, 250);
        TicketingContract::adjust_resale_funds(&env, &token.address, -250);
        assert_eq!(
            TicketingContract::resale_funds_outstanding(&env, &token.address),
            0
        );
    });
}
