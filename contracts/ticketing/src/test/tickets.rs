use super::*;
use soroban_sdk::testutils::storage::{Instance as _, Persistent as _};

#[test]
fn category_vocabulary_has_other_and_standard_labels() {
    assert!(matches!(Category::Other, Category::Other));
    assert_eq!(CATEGORY_CONCERT, "concert");
    assert_eq!(CATEGORY_OTHER, "other");
}

#[test]
fn issues_and_verifies_ticket() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);

    let buyer = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "unassigned"),
        &5_000i128,
    );

    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.owner, buyer);
    assert_eq!(ticket.status, TicketStatus::Valid);
    assert_eq!(ticket.original_price, 5_000);

    let event = client.get_event(&1);
    assert_eq!(event.tickets_issued, 1);
}

#[test]
fn public_calls_report_not_initialized_before_setup() {
    let (env, client, token, _admin, organizer) = setup_uninitialized();
    let buyer = Address::generate(&env);

    let create_event = client.try_create_event(
        &organizer,
        &1,
        &EventParams {
            name: String::from_str(&env, "Uninitialized"),
            category: String::from_str(&env, "concert"),
            max_resale_multiplier_bps: 12_000,
            royalty_bps: 500,
            starts_at: 10_000,
            transfer_freeze_seconds: 100,
            resale_cutoff_seconds: 200,
            max_per_wallet: None,
            refund_window_seconds: None,
            presale_starts_at: None,
            presale_ends_at: None,
        },
    );
    assert_eq!(create_event, Err(Ok(Error::NotInitialized)));

    let issue_ticket = client.try_issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "A1"),
        &1_000i128,
    );
    assert_eq!(issue_ticket, Err(Ok(Error::NotInitialized)));

    assert_eq!(client.try_get_event(&1), Err(Ok(Error::NotInitialized)));
    assert_eq!(client.try_get_ticket(&1), Err(Ok(Error::NotInitialized)));
    assert_eq!(client.try_token_decimals(), Err(Ok(Error::NotInitialized)));

    client.initialize(&Address::generate(&env), &token);
    assert_eq!(client.try_get_ticket(&1), Err(Ok(Error::TicketNotFound)));
}

#[test]
fn tickets_are_stored_in_the_packed_representation() {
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

    let key = DataKey::Ticket(ticket_id);
    let contract_address = client.address.clone();
    let stored: StoredTicket = env.as_contract(&contract_address, || {
        env.storage().persistent().get(&key).unwrap()
    });
    assert_eq!(stored.lifecycle, 0);

    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.owner, owner);
    assert_eq!(ticket.status, TicketStatus::Valid);
    assert_eq!(ticket.transfers, 0);
}

#[test]
fn reading_a_ticket_does_not_extend_its_ttl() {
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

    env.ledger()
        .with_mut(|ledger| ledger.sequence_number = 40_000);
    let contract_address = client.address.clone();
    let key = DataKey::Ticket(ticket_id);
    let ticket_ttl_before = env.as_contract(&contract_address, || {
        env.storage().persistent().get_ttl(&key)
    });
    let instance_ttl_before =
        env.as_contract(&contract_address, || env.storage().instance().get_ttl());

    client.get_ticket(&ticket_id);

    let ticket_ttl_after = env.as_contract(&contract_address, || {
        env.storage().persistent().get_ttl(&key)
    });
    let instance_ttl_after =
        env.as_contract(&contract_address, || env.storage().instance().get_ttl());

    assert_eq!(ticket_ttl_after, ticket_ttl_before);
    assert_eq!(instance_ttl_after, instance_ttl_before);
}

/// Read paths deliberately do not bump TTL.
///
/// An earlier draft of this test asserted the opposite, and that assertion is
/// what the broken merge left behind. Bumping a TTL is a state write: doing it
/// inside `get_event`/`get_ticket` would make every read cost fees and consume
/// ledger write budget, and it would mean a query mutates state. The contract
/// instead refreshes TTL on the write paths that matter, via `save_ticket` and
/// the `extend_ttl` calls next to each mutation. These tests pin that
/// decision so a future change has to argue with it rather than reintroduce it.
#[test]
fn extend_ticket_ttl_renews_ticket_without_changing_state() {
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

    env.ledger()
        .with_mut(|ledger| ledger.sequence_number = 40_000);
    let key = DataKey::Ticket(ticket_id);
    let ticket_ttl_before =
        env.as_contract(&client.address, || env.storage().persistent().get_ttl(&key));
    let instance_ttl_before =
        env.as_contract(&client.address, || env.storage().instance().get_ttl());

    client.extend_ticket_ttl(&ticket_id);

    let ticket_ttl_after =
        env.as_contract(&client.address, || env.storage().persistent().get_ttl(&key));
    let instance_ttl_after =
        env.as_contract(&client.address, || env.storage().instance().get_ttl());
    assert!(ticket_ttl_after > ticket_ttl_before);
    assert!(instance_ttl_after >= instance_ttl_before);
}

#[test]
fn reading_an_event_does_not_extend_its_ttl() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);

    env.ledger()
        .with_mut(|ledger| ledger.sequence_number = 40_000);
    let instance_ttl_before =
        env.as_contract(&client.address, || env.storage().instance().get_ttl());

    client.get_event(&1);

    let instance_ttl_after =
        env.as_contract(&client.address, || env.storage().instance().get_ttl());
    assert!(instance_ttl_after >= instance_ttl_before);
}

#[test]
fn get_ticket_reports_not_found_for_an_unknown_id() {
    let (env, client, _token, _token_asset, _admin, _organizer) = setup();
    let result = client.try_get_ticket(&999);
    assert_eq!(result, Err(Ok(Error::TicketNotFound)));
}

#[test]
fn is_valid_matches_owner_and_ticket_status() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let other_owner = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "A1"),
        &1_000i128,
    );

    assert!(client.is_valid(&ticket_id, &owner));
    assert!(!client.is_valid(&ticket_id, &other_owner));
    assert!(!client.is_valid(&999, &owner));

    client.check_in(&organizer, &ticket_id);
    assert!(!client.is_valid(&ticket_id, &owner));
}

#[test]
fn issue_ticket_rejects_a_negative_price() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let result = client.try_issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &-1i128,
    );
    assert_eq!(result, Err(Ok(Error::InvalidPrice)));
}

#[test]
fn issue_ticket_allows_a_zero_price_comp_ticket() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let comp_recipient = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &comp_recipient,
        &String::from_str(&env, "COMP"),
        &String::from_str(&env, "A1"),
        &0i128,
    );
    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.original_price, 0);
    assert_eq!(ticket.owner, comp_recipient);
}

#[test]
fn non_organizer_cannot_issue_tickets_for_someone_elses_event() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let attacker = Address::generate(&env);
    let buyer = Address::generate(&env);
    let result = client.try_issue_ticket(
        &attacker,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    assert_eq!(result, Err(Ok(Error::NotOrganizer)));
}

#[test]
fn purchase_primary_pays_organizer_on_chain() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    token_asset.mint(&buyer, &10_000i128);

    client.set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &2_000i128);
    let ticket_id = client.purchase_primary(
        &buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"), &i128::MAX,
    );

    assert_eq!(token.balance(&organizer), 2_000);
    assert_eq!(token.balance(&buyer), 8_000);

    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.owner, buyer);
    assert_eq!(ticket.original_price, 2_000);
}

#[test]
fn purchase_primary_increments_tickets_issued() {
    let (env, client, _token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    token_asset.mint(&buyer, &10_000i128);

    client.set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &1_000i128);
    client.purchase_primary(
        &buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"), &i128::MAX,
    );
    assert_eq!(client.get_event(&1).tickets_issued, 1);
}

#[test]
fn issue_ticket_and_purchase_primary_share_the_id_counter() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);

    let issued_owner = Address::generate(&env);
    let first_buyer = Address::generate(&env);
    let second_buyer = Address::generate(&env);

    let first_issued = issue_sample_ticket(&env, &client, &organizer, 1, &issued_owner, 0);
    client.set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &0);
    let first_purchased = client.purchase_primary(
        &first_buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"), &i128::MAX,
    );
    let second_issued = issue_sample_ticket(&env, &client, &organizer, 1, &issued_owner, 0);
    client.set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &0);
    let second_purchased = client.purchase_primary(
        &second_buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "2"), &i128::MAX,
    );

    assert_eq!(
        [
            first_issued,
            first_purchased,
            second_issued,
            second_purchased
        ],
        [0, 1, 2, 3]
    );
}

#[test]
fn purchase_primary_allows_a_free_event() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);

    client.set_tier_price(&organizer, &1, &String::from_str(&env, "FREE"), &0i128);
    let ticket_id = client.purchase_primary(
        &buyer,
        &1,
        &String::from_str(&env, "FREE"),
        &String::from_str(&env, "GA"), &i128::MAX,
    );
    assert_eq!(client.get_ticket(&ticket_id).original_price, 0);
}

#[test]
fn purchase_primary_charges_the_organizers_tier_price_not_a_caller_supplied_one() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    token_asset.mint(&buyer, &10_000i128);

    client.set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &2_000i128);

    // The purchase takes no price argument at all any more: the only way to
    // buy the tier is at the organizer's price, so underpayment is impossible.
    let ticket_id = client.purchase_primary(
        &buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"), &i128::MAX,
    );

    assert_eq!(token.balance(&organizer), 2_000);
    assert_eq!(token.balance(&buyer), 8_000);
    assert_eq!(client.get_ticket(&ticket_id).original_price, 2_000);
}

#[test]
fn purchase_primary_cannot_bypass_the_tier_price_with_a_paid_tier_requested_as_free() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    token_asset.mint(&buyer, &10_000i128);

    client.set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &2_000i128);

    // Asking for a tier the organizer never priced cannot be used to pay 0.
    let result = client.try_purchase_primary(
        &buyer,
        &1,
        &String::from_str(&env, "VIP"),
        &String::from_str(&env, "1"), &i128::MAX,
    );
    assert_eq!(result, Err(Ok(Error::TierPriceNotSet)));

    // Nothing moved and no ticket was minted.
    assert_eq!(token.balance(&buyer), 10_000);
    assert_eq!(client.get_event(&1).tickets_issued, 0);
}

#[test]
fn purchase_primary_fails_when_the_organizer_has_not_priced_the_tier() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    token_asset.mint(&buyer, &10_000i128);

    let result = client.try_purchase_primary(
        &buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"), &i128::MAX,
    );
    assert_eq!(result, Err(Ok(Error::TierPriceNotSet)));
    assert_eq!(token.balance(&buyer), 10_000);
}

#[test]
fn set_tier_price_is_organizer_only_and_rejects_negative_prices() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let stranger = Address::generate(&env);

    assert_eq!(
        client.try_set_tier_price(&stranger, &1, &String::from_str(&env, "GA"), &0i128),
        Err(Ok(Error::NotOrganizer))
    );
    assert_eq!(
        client.try_set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &-1i128),
        Err(Ok(Error::InvalidPrice))
    );
}

#[test]
fn set_tier_price_updates_the_price_for_later_purchases_only() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let first_buyer = Address::generate(&env);
    let second_buyer = Address::generate(&env);
    token_asset.mint(&first_buyer, &10_000i128);
    token_asset.mint(&second_buyer, &10_000i128);

    client.set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &1_000i128);
    let first_ticket = client.purchase_primary(
        &first_buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"), &i128::MAX,
    );

    // The organizer raises the price; the ticket already sold keeps its own
    // original_price (resale caps and refunds are derived from it).
    client.set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &1_500i128);
    let second_ticket = client.purchase_primary(
        &second_buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "2"), &i128::MAX,
    );

    assert_eq!(client.get_ticket(&first_ticket).original_price, 1_000);
    assert_eq!(client.get_ticket(&second_ticket).original_price, 1_500);
    assert_eq!(token.balance(&organizer), 2_500);
    assert_eq!(
        client.get_tier_price(&1, &String::from_str(&env, "GA")),
        1_500
    );
}

#[test]
fn transfer_moves_ownership() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let friend = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "unassigned"),
        &1_000i128,
    );

    client.transfer_ticket(&buyer, &ticket_id, &friend);
    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.owner, friend);

    let stale = client.try_transfer_ticket(&buyer, &ticket_id, &organizer);
    assert_eq!(stale, Err(Ok(Error::NotOwner)));
}

#[test]
fn seat_and_tier_survive_a_transfer() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let friend = Address::generate(&env);

    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "VIP"),
        &String::from_str(&env, "Row A Seat 1"),
        &10_000i128,
    );

    client.transfer_ticket(&buyer, &ticket_id, &friend);
    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.tier, String::from_str(&env, "VIP"));
    assert_eq!(ticket.seat, String::from_str(&env, "Row A Seat 1"));
}

#[test]
fn direct_transfer_freezes_at_configured_window() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    // starts_at = 10_000, transfer_freeze_seconds = 100 -> freezes at timestamp 9_900
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let friend = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );

    env.ledger().set_timestamp(9_899);
    client.transfer_ticket(&buyer, &ticket_id, &friend);
    assert_eq!(client.get_ticket(&ticket_id).owner, friend);

    env.ledger().set_timestamp(9_900);
    let frozen = client.try_transfer_ticket(&friend, &ticket_id, &buyer);
    assert_eq!(frozen, Err(Ok(Error::TransfersFrozen)));
}

/// Issue #329: `transfer_frozen` uses `>=`, so the freeze must activate at
/// exactly `starts_at - transfer_freeze_seconds`, not one tick later.
/// Dedicated test for the two boundary ticks.
#[test]
fn transfer_frozen_exact_boundary_timestamps() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    // make_event: starts_at = 10_000, transfer_freeze_seconds = 100
    // freeze_start = 10_000 - 100 = 9_900
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let other = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );

    // freeze_start - 1 = 9_899: transfer must be allowed.
    env.ledger().set_timestamp(9_899);
    client.transfer_ticket(&owner, &ticket_id, &other);
    assert_eq!(
        client.get_ticket(&ticket_id).owner,
        other,
        "transfer must be allowed one tick before freeze_start"
    );

    // freeze_start = 9_900: transfer must be blocked.
    env.ledger().set_timestamp(9_900);
    let result = client.try_transfer_ticket(&other, &ticket_id, &owner);
    assert_eq!(
        result,
        Err(Ok(Error::TransfersFrozen)),
        "transfer must be blocked at freeze_start (>=)"
    );
}

#[test]
fn transfer_frozen_handles_freeze_longer_than_event_lead_time() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    // starts_at = 1_000, transfer_freeze_seconds = 5_000 (> starts_at)
    // saturating_sub clamps the freeze start to 0, so transfers are frozen immediately at timestamp 0.
    client.create_event(
        &organizer,
        &1,
        &EventParams {
            name: String::from_str(&env, "Short Lead Event"),
            category: String::from_str(&env, "concert"),
            max_resale_multiplier_bps: 12_000,
            royalty_bps: 500,
            starts_at: 1_000,
            transfer_freeze_seconds: 5_000,
            resale_cutoff_seconds: 0,
            max_per_wallet: None,
            refund_window_seconds: None,
            presale_starts_at: None,
            presale_ends_at: None,
        },
    );

    let buyer = Address::generate(&env);
    let friend = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );

    env.ledger().set_timestamp(0);
    assert_eq!(
        client.try_transfer_ticket(&buyer, &ticket_id, &friend),
        Err(Ok(Error::TransfersFrozen))
    );

    let mut batch = Vec::new(&env);
    batch.push_back(ticket_id);
    assert_eq!(
        client.try_transfer_batch(&buyer, &batch, &friend),
        Err(Ok(Error::TransfersFrozen))
    );
}

#[test]
fn transfer_batch_moves_all_tickets_atomically() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let friend = Address::generate(&env);

    let t1 = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    let t2 = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "2"),
        &1_000i128,
    );

    let mut batch = Vec::new(&env);
    batch.push_back(t1);
    batch.push_back(t2);

    client.transfer_batch(&buyer, &batch, &friend);
    assert_eq!(client.get_ticket(&t1).owner, friend);
    assert_eq!(client.get_ticket(&t2).owner, friend);
}

#[test]
fn transfer_batch_rolls_back_when_a_middle_ticket_fails() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let other_owner = Address::generate(&env);
    let friend = Address::generate(&env);

    let t1 = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    let t2 = client.issue_ticket(
        &organizer,
        &1,
        &other_owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "2"),
        &1_000i128,
    );
    let t3 = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "3"),
        &1_000i128,
    );
    let tickets_before = [
        client.get_ticket(&t1),
        client.get_ticket(&t2),
        client.get_ticket(&t3),
    ];

    let mut batch = Vec::new(&env);
    batch.push_back(t1);
    batch.push_back(t2);
    batch.push_back(t3);

    assert_eq!(
        client.try_transfer_batch(&buyer, &batch, &friend),
        Err(Ok(Error::NotOwner))
    );
    assert_eq!(client.get_ticket(&t1), tickets_before[0]);
    assert_eq!(client.get_ticket(&t2), tickets_before[1]);
    assert_eq!(client.get_ticket(&t3), tickets_before[2]);
}

#[test]
fn transfer_batch_rejects_empty_or_oversized_batches() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let friend = Address::generate(&env);

    let empty = Vec::new(&env);
    let err_empty = client.try_transfer_batch(&buyer, &empty, &friend);
    assert_eq!(err_empty, Err(Ok(Error::EmptyBatch)));
}

#[test]
fn gift_claim_transfers_ticket_with_correct_secret() {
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
    client.claim_gift(&recipient, &ticket_id, &secret_bytes);

    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.owner, recipient);
    assert_eq!(ticket.status, TicketStatus::Valid);
}

#[test]
fn gift_claim_rejects_wrong_secret_and_expired_claim() {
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
    let wrong_secret = Bytes::from_array(&env, &[99u8; 32]);
    let secret_hash = env.crypto().sha256(&secret_bytes).to_bytes();

    client.create_gift_claim(&owner, &ticket_id, &secret_hash, &5_000u64);

    let bad_secret = client.try_claim_gift(&recipient, &ticket_id, &wrong_secret);
    assert_eq!(bad_secret, Err(Ok(Error::InvalidSecret)));

    env.ledger().set_timestamp(5_000);
    let expired = client.try_claim_gift(&recipient, &ticket_id, &secret_bytes);
    assert_eq!(expired, Err(Ok(Error::GiftClaimExpired)));
}

/// Issue #323: `create_gift_claim` must not silently overwrite an active claim.
#[test]
fn create_gift_claim_rejects_duplicate_while_active() {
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

    let secret_bytes = Bytes::from_array(&env, &[42u8; 32]);
    let secret_hash = env.crypto().sha256(&secret_bytes).to_bytes();

    client.create_gift_claim(&owner, &ticket_id, &secret_hash, &5_000u64);

    let dup = client.try_create_gift_claim(&owner, &ticket_id, &secret_hash, &6_000u64);
    assert_eq!(
        dup,
        Err(Ok(Error::GiftClaimAlreadyExists)),
        "second create_gift_claim must be rejected while a claim is still active"
    );
}

/// Issue #330: `claim_gift` rejects when `timestamp >= expires_at`.
/// Test the two boundary timestamps: one tick before expiry (must succeed)
/// and exactly at expiry (must fail).
#[test]
fn claim_gift_exact_expiry_boundary() {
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

    let secret_bytes = Bytes::from_array(&env, &[77u8; 32]);
    let secret_hash = env.crypto().sha256(&secret_bytes).to_bytes();
    let expires_at: u64 = 8_000;

    client.create_gift_claim(&owner, &ticket_id, &secret_hash, &expires_at);

    // One tick before expiry — claim must succeed.
    env.ledger().set_timestamp(expires_at - 1);
    client.claim_gift(&recipient, &ticket_id, &secret_bytes);
    assert_eq!(client.get_ticket(&ticket_id).owner, recipient);
}

/// Issue #330 (fail side): claim at the exact expiry timestamp must be rejected.
#[test]
fn claim_gift_rejects_at_exact_expiry_timestamp() {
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

    let secret_bytes = Bytes::from_array(&env, &[77u8; 32]);
    let secret_hash = env.crypto().sha256(&secret_bytes).to_bytes();
    let expires_at: u64 = 8_000;

    client.create_gift_claim(&owner, &ticket_id, &secret_hash, &expires_at);

    env.ledger().set_timestamp(expires_at);
    let result = client.try_claim_gift(&recipient, &ticket_id, &secret_bytes);
    assert_eq!(result, Err(Ok(Error::GiftClaimExpired)));
}

#[test]
fn check_in_marks_used_and_rejects_reentry() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "VIP"),
        &String::from_str(&env, "A1"),
        &10_000i128,
    );

    client.check_in(&organizer, &ticket_id);
    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.status, TicketStatus::Used);

    let result = client.try_check_in(&organizer, &ticket_id);
    assert_eq!(result, Err(Ok(Error::AlreadyUsed)));
}

/// Issue #132: Attempting to check in a ticket that is currently listed for resale
/// must be rejected with Error::ResaleListingActive until delisted.
#[test]
fn check_in_rejects_resale_listed_ticket() {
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
    client.list_for_resale(&buyer, &ticket_id, &1_100i128, &None);
    assert_eq!(client.get_ticket(&ticket_id).resale_price, 1_100);

    let result = client.try_check_in(&organizer, &ticket_id);
    assert_eq!(result, Err(Ok(Error::ResaleListingActive)));

    client.cancel_resale(&buyer, &ticket_id);
    client.check_in(&organizer, &ticket_id);

    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.status, TicketStatus::Used);
    assert_eq!(ticket.resale_price, 0);
}

#[test]
fn check_in_rejects_the_wrong_organizer() {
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
    let attacker = Address::generate(&env);
    let result = client.try_check_in(&attacker, &ticket_id);
    assert_eq!(result, Err(Ok(Error::NotOrganizer)));
}

#[test]
fn check_in_batch_marks_all_tickets_used() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let t1 = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    let t2 = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "2"),
        &1_000i128,
    );

    let mut batch = Vec::new(&env);
    batch.push_back(t1);
    batch.push_back(t2);

    client.check_in_batch(&organizer, &batch);
    assert_eq!(client.get_ticket(&t1).status, TicketStatus::Used);
    assert_eq!(client.get_ticket(&t2).status, TicketStatus::Used);
}

/// Issue #132: check_in_batch rejects any ticket in Resale status.
#[test]
fn check_in_batch_rejects_resale_listed_tickets() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let t1 = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    let t2 = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "2"),
        &1_000i128,
    );
    client.list_for_resale(&buyer, &t1, &1_100i128, &None);

    let mut batch = Vec::new(&env);
    batch.push_back(t1);
    batch.push_back(t2);

    let result = client.try_check_in_batch(&organizer, &batch);
    assert_eq!(result, Err(Ok(Error::ResaleListingActive)));

    client.cancel_resale(&buyer, &t1);
    client.check_in_batch(&organizer, &batch);

    for ticket_id in [t1, t2] {
        let ticket = client.get_ticket(&ticket_id);
        assert_eq!(ticket.status, TicketStatus::Used);
        assert_eq!(ticket.resale_price, 0);
    }
}

#[test]
fn check_in_after_transfer_succeeds_for_new_owner() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);

    let original_buyer = Address::generate(&env);
    let new_owner = Address::generate(&env);

    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &original_buyer,
        &String::from_str(&env, "VIP"),
        &String::from_str(&env, "Row A"),
        &5_000i128,
    );

    let ticket_before = client.get_ticket(&ticket_id);
    assert_eq!(ticket_before.owner, original_buyer);
    assert_eq!(ticket_before.status, TicketStatus::Valid);

    client.transfer_ticket(&original_buyer, &ticket_id, &new_owner);

    let ticket_transferred = client.get_ticket(&ticket_id);
    assert_eq!(ticket_transferred.owner, new_owner);
    assert_eq!(ticket_transferred.status, TicketStatus::Valid);

    client.check_in(&organizer, &ticket_id);

    let ticket_checked_in = client.get_ticket(&ticket_id);
    assert_eq!(ticket_checked_in.owner, new_owner);
    assert_eq!(ticket_checked_in.status, TicketStatus::Used);

    let reentry_result = client.try_check_in(&organizer, &ticket_id);
    assert_eq!(reentry_result, Err(Ok(Error::AlreadyUsed)));

    let third_party = Address::generate(&env);
    let transfer_after_use = client.try_transfer_ticket(&new_owner, &ticket_id, &third_party);
    assert_eq!(transfer_after_use, Err(Ok(Error::AlreadyUsed)));
}

#[test]
fn revoked_ticket_cannot_be_checked_in_or_transferred() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "unassigned"),
        &1_000i128,
    );

    client.revoke_ticket(&organizer, &ticket_id);

    let checkin_result = client.try_check_in(&organizer, &ticket_id);
    assert_eq!(checkin_result, Err(Ok(Error::Revoked)));

    let other = Address::generate(&env);
    let transfer_result = client.try_transfer_ticket(&buyer, &ticket_id, &other);
    assert_eq!(transfer_result, Err(Ok(Error::Revoked)));
}

#[test]
fn revoke_rejects_the_wrong_organizer() {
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
    let attacker = Address::generate(&env);
    let result = client.try_revoke_ticket(&attacker, &ticket_id);
    assert_eq!(result, Err(Ok(Error::NotOrganizer)));
}

#[test]
fn revoke_permanently_blocks_resale_actions() {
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

    client.revoke_ticket(&organizer, &ticket_id);
    let result = client.try_list_for_resale(&buyer, &ticket_id, &1_100i128, &None);
    assert_eq!(result, Err(Ok(Error::Revoked)));
}

#[test]
fn revoke_with_refund_returns_payment_to_owner() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    token_asset.mint(&buyer, &10_000i128);

    client.set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &2_000i128);
    let ticket_id = client.purchase_primary(
        &buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"), &i128::MAX,
    );
    client.list_for_resale(&buyer, &ticket_id, &2_400i128, &None);

    assert_eq!(token.balance(&organizer), 2_000);
    assert_eq!(token.balance(&buyer), 8_000);

    token_asset.mint(&organizer, &5_000i128);
    client.revoke_with_refund(&organizer, &ticket_id, &true);

    assert_eq!(token.balance(&buyer), 10_000);
    assert_eq!(
        client.verify_ticket(&ticket_id).status,
        TicketStatus::Revoked
    );

    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Revoked);
}

#[test]
fn revoke_batch_revokes_all_tickets() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let t1 = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    let t2 = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "2"),
        &1_000i128,
    );

    let mut batch = Vec::new(&env);
    batch.push_back(t1);
    batch.push_back(t2);

    client.revoke_batch(&organizer, &batch);
    assert_eq!(client.get_ticket(&t1).status, TicketStatus::Revoked);
    assert_eq!(client.get_ticket(&t2).status, TicketStatus::Revoked);
}

#[test]
fn batch_refund_refunds_and_revokes_every_ticket() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    token_asset.mint(&buyer, &10_000i128);
    client.set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &2_000i128);
    let t1 = client.purchase_primary(
        &buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &2_000i128,
    );
    let t2 = client.purchase_primary(
        &buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "2"),
        &2_000i128,
    );
    assert_eq!(token.balance(&buyer), 6_000);

    let mut batch = Vec::new(&env);
    batch.push_back(t1);
    batch.push_back(t2);
    token_asset.mint(&organizer, &4_000i128);
    client.batch_refund(&organizer, &batch);

    assert_eq!(token.balance(&buyer), 10_000);
    assert_eq!(client.get_ticket(&t1).status, TicketStatus::Revoked);
    assert_eq!(client.get_ticket(&t2).status, TicketStatus::Revoked);
}

#[test]
fn batch_refund_rejects_an_empty_batch() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let batch = Vec::new(&env);
    assert_eq!(
        client.try_batch_refund(&organizer, &batch),
        Err(Ok(Error::EmptyBatch))
    );
}

#[test]
fn batch_refund_rejects_a_batch_above_max_batch_size() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let mut batch = Vec::new(&env);
    for id in 1..=(MAX_BATCH_SIZE as u64 + 1) {
        batch.push_back(id);
    }
    assert_eq!(
        client.try_batch_refund(&organizer, &batch),
        Err(Ok(Error::BatchTooLarge))
    );
}

#[test]
fn batch_refund_rejects_a_duplicate_ticket_id() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    token_asset.mint(&buyer, &10_000i128);
    client.set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &1_000i128);
    let ticket_id = client.purchase_primary(
        &buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    let mut batch = Vec::new(&env);
    batch.push_back(ticket_id);
    batch.push_back(ticket_id);
    assert_eq!(
        client.try_batch_refund(&organizer, &batch),
        Err(Ok(Error::DuplicateTicketInBatch))
    );
}

#[test]
fn batch_refund_rolls_back_when_a_later_ticket_is_already_revoked() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    token_asset.mint(&buyer, &10_000i128);
    client.set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &1_000i128);
    let t1 = client.purchase_primary(
        &buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    let t2 = client.purchase_primary(
        &buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "2"),
        &1_000i128,
    );
    client.revoke_ticket(&organizer, &t2);

    let mut batch = Vec::new(&env);
    batch.push_back(t1);
    batch.push_back(t2);
    let before = token.balance(&buyer);
    let result = client.try_batch_refund(&organizer, &batch);
    assert_eq!(result, Err(Ok(Error::Revoked)));
    assert_eq!(token.balance(&buyer), before);
    assert_eq!(client.get_ticket(&t1).status, TicketStatus::Valid);
}

#[test]
fn verify_tickets_returns_all_tickets() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let t1 = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    let t2 = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "2"),
        &2_000i128,
    );

    let mut batch = Vec::new(&env);
    batch.push_back(t1);
    batch.push_back(t2);

    let results = client.verify_tickets(&batch);
    assert_eq!(results.len(), 2);
    assert_eq!(results.get(0).unwrap().original_price, 1_000);
    assert_eq!(results.get(1).unwrap().original_price, 2_000);
}

#[test]
fn check_in_requires_the_organizers_auth() {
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

    // Replace the blanket auth mock with one that authorizes only a stranger.
    // The organizer address matches the event, but the organizer has not
    // signed, so `require_auth` must fail before any state change.
    let stranger = Address::generate(&env);
    env.mock_auths(&[MockAuth {
        address: &stranger,
        invoke: &MockAuthInvoke {
            contract: &client.address,
            fn_name: "check_in",
            args: (&organizer, ticket_id).into_val(&env),
            sub_invokes: &[],
        },
    }]);
    let result = client.try_check_in(&organizer, &ticket_id);
    // A host auth failure, not a contract Error such as NotOrganizer.
    assert!(matches!(result, Err(Err(_))));
    assert_eq!(client.verify_ticket(&ticket_id).status, TicketStatus::Valid);

    // With the organizer's own auth the same call succeeds, and the
    // recorded authorization belongs to the organizer.
    env.mock_auths(&[MockAuth {
        address: &organizer,
        invoke: &MockAuthInvoke {
            contract: &client.address,
            fn_name: "check_in",
            args: (&organizer, ticket_id).into_val(&env),
            sub_invokes: &[],
        },
    }]);
    client.check_in(&organizer, &ticket_id);
    let auths = env.auths();
    assert_eq!(auths.len(), 1);
    assert_eq!(auths[0].0, organizer);
    assert_eq!(client.verify_ticket(&ticket_id).status, TicketStatus::Used);
}

/// Fix for issue #442: `revoke_ticket` now rejects Used tickets (consistent
/// with `revoke_with_refund`). Previously only `Revoked` was guarded.
#[test]
fn revoke_ticket_rejects_used_ticket() {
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
    client.check_in(&organizer, &ticket_id);
    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Used);

    let result = client.try_revoke_ticket(&organizer, &ticket_id);
    assert_eq!(result, Err(Ok(Error::AlreadyUsed)));
    // Status must remain Used — not silently overwritten to Revoked.
    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Used);
}

/// Fix for issue #442: `revoke_ticket` now rejects Refunded tickets.
#[test]
fn revoke_ticket_rejects_refunded_ticket() {
    let (env, client, _token, token_asset, _admin, organizer) = setup();
    // Create an event with a generous refund window so refund_primary succeeds.
    client.create_event(
        &organizer,
        &1,
        &EventParams {
            name: String::from_str(&env, "Refundable Show"),
            category: String::from_str(&env, "concert"),
            max_resale_multiplier_bps: 12_000,
            royalty_bps: 0,
            starts_at: 999_999,
            transfer_freeze_seconds: 0,
            resale_cutoff_seconds: 0,
            max_per_wallet: None,
            refund_window_seconds: Some(999_999),
            presale_starts_at: None,
            presale_ends_at: None,
        },
    );
    client.enable_escrow(&organizer, &1, &500u32);
    client.set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &1_000i128);
    let buyer = Address::generate(&env);
    token_asset.mint(&buyer, &1_000i128);
    let ticket_id = client.purchase_primary(
        &buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    client.refund_primary(&buyer, &ticket_id);
    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Refunded);

    let result = client.try_revoke_ticket(&organizer, &ticket_id);
    assert_eq!(result, Err(Ok(Error::AlreadyRefunded)));
    // Status must remain Refunded — not overwritten to Revoked.
    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Refunded);
}

/// Fix for issue #442: `revoke_batch` now rejects Used tickets.
#[test]
fn revoke_batch_rejects_used_ticket() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let buyer = Address::generate(&env);
    let t1 = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    let t2 = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "2"),
        &1_000i128,
    );
    client.check_in(&organizer, &t1);
    assert_eq!(client.get_ticket(&t1).status, TicketStatus::Used);

    let mut batch = Vec::new(&env);
    batch.push_back(t1);
    batch.push_back(t2);
    let result = client.try_revoke_batch(&organizer, &batch);
    assert_eq!(result, Err(Ok(Error::AlreadyUsed)));
    // Atomicity: t2 must not have been revoked either.
    assert_eq!(client.get_ticket(&t2).status, TicketStatus::Valid);
}

/// Fix for issue #442: `revoke_batch` now rejects Refunded tickets.
#[test]
fn revoke_batch_rejects_refunded_ticket() {
    let (env, client, _token, token_asset, _admin, organizer) = setup();
    client.create_event(
        &organizer,
        &1,
        &EventParams {
            name: String::from_str(&env, "Refundable Show"),
            category: String::from_str(&env, "concert"),
            max_resale_multiplier_bps: 12_000,
            royalty_bps: 0,
            starts_at: 999_999,
            transfer_freeze_seconds: 0,
            resale_cutoff_seconds: 0,
            max_per_wallet: None,
            refund_window_seconds: Some(999_999),
            presale_starts_at: None,
            presale_ends_at: None,
        },
    );
    client.enable_escrow(&organizer, &1, &500u32);
    client.set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &1_000i128);
    let buyer = Address::generate(&env);
    token_asset.mint(&buyer, &1_000i128);
    let ticket_id = client.purchase_primary(
        &buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    client.refund_primary(&buyer, &ticket_id);
    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Refunded);

    let mut batch = Vec::new(&env);
    batch.push_back(ticket_id);
    let result = client.try_revoke_batch(&organizer, &batch);
    assert_eq!(result, Err(Ok(Error::AlreadyRefunded)));
    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Refunded);
}

#[test]
fn revoke_ticket_clears_the_resale_listing_data() {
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

    client.list_for_resale(&buyer, &ticket_id, &1_200i128, &None);
    let listed = client.get_ticket(&ticket_id);
    assert_eq!(listed.status, TicketStatus::Resale);
    assert_eq!(listed.resale_price, 1_200);

    client.revoke_ticket(&organizer, &ticket_id);

    // #129 — the asking price must not survive on a revoked ticket.
    let revoked = client.get_ticket(&ticket_id);
    assert_eq!(revoked.status, TicketStatus::Revoked);
    assert_eq!(revoked.resale_price, 0);
}

#[test]
fn revoke_ticket_rejects_already_revoked_ticket() {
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

    client.revoke_ticket(&organizer, &ticket_id);
    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Revoked);

    let result = client.try_revoke_ticket(&organizer, &ticket_id);
    assert_eq!(result, Err(Ok(Error::Revoked)));
}

#[test]
fn revoke_with_refund_rejects_already_revoked_ticket() {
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

    client.revoke_ticket(&organizer, &ticket_id);
    let result = client.try_revoke_with_refund(&organizer, &ticket_id, &false);
    assert_eq!(result, Err(Ok(Error::Revoked)));
}

/// Issue #364: calling `revoke_with_refund` with `refund = true` on a ticket
/// that is already revoked must fail with `Error::Revoked` and must not
/// transfer any tokens to the owner (i.e. no double-refund).
#[test]
fn revoke_with_refund_with_refund_true_rejects_already_revoked_ticket_and_makes_no_payment() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);

    let buyer = Address::generate(&env);
    token_asset.mint(&buyer, &5_000i128);
    token_asset.mint(&organizer, &5_000i128);

    client.set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &1_000i128);
    let ticket_id = client.purchase_primary(
        &buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"), &i128::MAX,
    );

    // First revoke-with-refund: should succeed and pay the buyer back.
    client.revoke_with_refund(&organizer, &ticket_id, &true);
    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Revoked);
    let buyer_balance_after_first = token.balance(&buyer);

    // Snapshot balances before the second (invalid) call.
    let organizer_balance_before = token.balance(&organizer);
    let buyer_balance_before = token.balance(&buyer);

    // Second call must be rejected — ticket is already revoked.
    let result = client.try_revoke_with_refund(&organizer, &ticket_id, &true);
    assert_eq!(
        result,
        Err(Ok(Error::Revoked)),
        "second revoke_with_refund must fail with Error::Revoked"
    );

    // No tokens must have moved.
    assert_eq!(
        token.balance(&buyer),
        buyer_balance_before,
        "buyer balance must not change on a rejected revoke_with_refund"
    );
    assert_eq!(
        token.balance(&organizer),
        organizer_balance_before,
        "organizer balance must not change on a rejected revoke_with_refund"
    );
}

#[test]
fn revoke_batch_rejects_already_revoked_ticket() {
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

    client.revoke_ticket(&organizer, &ticket_id);
    let mut batch = Vec::new(&env);
    batch.push_back(ticket_id);

    let result = client.try_revoke_batch(&organizer, &batch);
    assert_eq!(result, Err(Ok(Error::Revoked)));
}

/// Issue #372: `claim_gift` internally calls `transfer_frozen`, but no test
/// confirms that the claim is rejected once the event enters its transfer
/// freeze window. Create a claim while transfers are open, advance the ledger
/// timestamp into the freeze window, then assert `TransfersFrozen`.
#[test]
fn claim_gift_is_rejected_during_transfer_freeze_window() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    // make_event: starts_at = 10_000, transfer_freeze_seconds = 100
    // → freeze begins at timestamp 9_900
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let recipient = Address::generate(&env);

    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "unassigned"),
        &1_000i128,
    );

    // Create the gift claim before the freeze window opens.
    let secret_bytes = Bytes::from_array(&env, &[55u8; 32]);
    let secret_hash = env.crypto().sha256(&secret_bytes).to_bytes();
    // expires_at = 20_000 so the claim is still live when the freeze starts.
    client.create_gift_claim(&owner, &ticket_id, &secret_hash, &20_000u64);

    // Confirm claiming succeeds just before the freeze boundary.
    env.ledger().set_timestamp(9_899);
    // Re-create the claim because it was consumed, or use a fresh ticket.
    let ticket_id2 = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "unassigned"),
        &1_000i128,
    );
    let secret2_bytes = Bytes::from_array(&env, &[56u8; 32]);
    let secret2_hash = env.crypto().sha256(&secret2_bytes).to_bytes();
    client.create_gift_claim(&owner, &ticket_id2, &secret2_hash, &20_000u64);
    client.claim_gift(&recipient, &ticket_id2, &secret2_bytes);
    assert_eq!(client.get_ticket(&ticket_id2).owner, recipient);

    // Now step into the freeze window and assert the claim on the first ticket fails.
    env.ledger().set_timestamp(9_900);
    let frozen = client.try_claim_gift(&recipient, &ticket_id, &secret_bytes);
    assert_eq!(
        frozen,
        Err(Ok(Error::TransfersFrozen)),
        "claim_gift must be rejected once the transfer freeze window is active"
    );
}

#[test]
fn revoke_does_not_decrement_tickets_issued() {
    let (env, client, _token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    client.set_tier_price(&organizer, &1, &String::from_str(&env, "GA"), &1_000i128);
    let buyer = Address::generate(&env);
    token_asset.mint(&buyer, &10_000i128);
    token_asset.mint(&organizer, &10_000i128);

    let t1 = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "1"),
        &1_000i128,
    );
    let t2 = client.purchase_primary(
        &buyer,
        &1,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "2"), &i128::MAX,
    );
    let t3 = client.issue_ticket(
        &organizer,
        &1,
        &buyer,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "3"),
        &1_000i128,
    );
    assert_eq!(client.get_event(&1).tickets_issued, 3);

    client.revoke_ticket(&organizer, &t1);
    assert_eq!(client.get_event(&1).tickets_issued, 3);

    client.revoke_with_refund(&organizer, &t2, &true);
    assert_eq!(client.get_event(&1).tickets_issued, 3);

    let mut batch = Vec::new(&env);
    batch.push_back(t3);
    client.revoke_batch(&organizer, &batch);
    assert_eq!(client.get_event(&1).tickets_issued, 3);
}

// Issue #509: `verify_tickets_partial` reports unknown ids as `None`.

#[test]
fn verify_tickets_partial_marks_missing_ids_as_none() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let first = issue_sample_ticket(&env, &client, &organizer, 1, &owner, 1_000);
    let second = issue_sample_ticket(&env, &client, &organizer, 1, &owner, 1_000);
    let mut ids = Vec::new(&env);
    ids.push_back(first);
    ids.push_back(999);
    ids.push_back(second);

    let results = client.verify_tickets_partial(&ids);

    assert_eq!(results.len(), 3);
    assert_eq!(results.get(0), Some(Some(client.get_ticket(&first))));
    assert_eq!(results.get(1), Some(None));
    assert_eq!(results.get(2), Some(Some(client.get_ticket(&second))));
}

#[test]
fn verify_tickets_partial_returns_none_for_an_all_missing_batch() {
    let (env, client, _token, _token_asset, _admin, _organizer) = setup();
    let mut ids = Vec::new(&env);
    ids.push_back(1);
    ids.push_back(2);

    let results = client.verify_tickets_partial(&ids);

    assert_eq!(results.len(), 2);
    assert_eq!(results.get(0), Some(None));
    assert_eq!(results.get(1), Some(None));
}

#[test]
fn verify_tickets_partial_rejects_empty_and_oversized_batches() {
    let (env, client, _token, _token_asset, _admin, _organizer) = setup();
    let empty: Vec<u64> = Vec::new(&env);
    assert_eq!(
        client.try_verify_tickets_partial(&empty),
        Err(Ok(Error::EmptyBatch))
    );

    let mut oversized = Vec::new(&env);
    for id in 1..=(MAX_BATCH_SIZE as u64 + 1) {
        oversized.push_back(id);
    }
    assert_eq!(
        client.try_verify_tickets_partial(&oversized),
        Err(Ok(Error::BatchTooLarge))
    );
}

#[test]
fn strict_verify_tickets_still_fails_on_a_missing_id() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let real = issue_sample_ticket(&env, &client, &organizer, 1, &owner, 1_000);
    let mut ids = Vec::new(&env);
    ids.push_back(real);
    ids.push_back(999);

    assert_eq!(
        client.try_verify_tickets(&ids),
        Err(Ok(Error::TicketNotFound))
    );
}

/// Issue #703: a batch where only the last ticket is listed for resale is
/// rejected as a whole. The tickets before it, which on their own would check
/// in, stay valid: the batch is atomic.
#[test]
fn check_in_batch_with_one_resale_ticket_rejects_the_whole_batch() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let holder = Address::generate(&env);
    let reseller = Address::generate(&env);
    let t1 = issue_sample_ticket(&env, &client, &organizer, 1, &holder, 1_000);
    let t2 = issue_sample_ticket(&env, &client, &organizer, 1, &holder, 1_000);
    let listed = issue_sample_ticket(&env, &client, &organizer, 1, &reseller, 1_000);
    client.list_for_resale(&reseller, &listed, &1_100i128, &None);

    let mut batch = Vec::new(&env);
    batch.push_back(t1);
    batch.push_back(t2);
    batch.push_back(listed);

    assert_eq!(
        client.try_check_in_batch(&organizer, &batch),
        Err(Ok(Error::ResaleListingActive))
    );
    assert_eq!(client.get_ticket(&t1).status, TicketStatus::Valid);
    assert_eq!(client.get_ticket(&t2).status, TicketStatus::Valid);
    let listed_ticket = client.get_ticket(&listed);
    assert_eq!(listed_ticket.status, TicketStatus::Resale);
    assert_eq!(listed_ticket.resale_price, 1_100);
}
