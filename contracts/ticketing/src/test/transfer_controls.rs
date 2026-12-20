use super::*;

fn make_event_with_options(
    env: &Env,
    client: &TicketingContractClient,
    organizer: &Address,
    event_id: u64,
    min_resale_multiplier_bps: Option<u32>,
    max_transfers_per_ticket: Option<u32>,
) {
    client.create_event_with_options(
        organizer,
        &event_id,
        &EventParams {
            name: String::from_str(env, "Controlled Event"),
            category: String::from_str(env, "concert"),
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
        &min_resale_multiplier_bps,
        &max_transfers_per_ticket,
    );
}

#[test]
fn resale_price_floor_is_enforced_when_configured() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event_with_options(&env, &client, &organizer, 1, Some(11_000), None);
    let owner = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "A1"),
        &1_000i128,
    );

    assert_eq!(
        client.try_list_for_resale(&owner, &ticket_id, &1_099i128, &None),
        Err(Ok(Error::ResalePriceBelowFloor))
    );
    client.list_for_resale(&owner, &ticket_id, &1_100i128, &None);
}

#[test]
fn transfer_limit_counts_direct_transfers() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event_with_options(&env, &client, &organizer, 1, None, Some(1));
    let owner = Address::generate(&env);
    let friend = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "A1"),
        &1_000i128,
    );

    client.transfer_ticket(&owner, &ticket_id, &friend);
    assert_eq!(client.get_ticket(&ticket_id).transfers, 1);
    assert_eq!(
        client.try_transfer_ticket(&friend, &ticket_id, &organizer),
        Err(Ok(Error::TransferLimitExceeded))
    );
}

#[test]
fn organizer_can_reassign_a_ticket_seat() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let ticket_id = client.issue_ticket(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "VIP"),
        &String::from_str(&env, "A1"),
        &1_000i128,
    );

    client.set_seat(&organizer, &ticket_id, &String::from_str(&env, "B4"));
    assert_eq!(
        client.get_ticket(&ticket_id).seat,
        String::from_str(&env, "B4")
    );
}

// ── Issue #701: transfer_batch enforces the transfer freeze window ───────────

fn two_tickets(env: &Env, client: &TicketingContractClient, organizer: &Address, owner: &Address) -> Vec<u64> {
    let mut ids = Vec::new(env);
    ids.push_back(issue_sample_ticket(env, client, organizer, 1, owner, 1_000));
    ids.push_back(issue_sample_ticket(env, client, organizer, 1, owner, 1_000));
    ids
}

#[test]
fn transfer_batch_is_rejected_inside_the_freeze_window() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1); // starts_at 10_000, freeze 100
    let owner = Address::generate(&env);
    let to = Address::generate(&env);
    let ids = two_tickets(&env, &client, &organizer, &owner);

    // The freeze starts at 10_000 - 100 = 9_900.
    env.ledger().set_timestamp(9_900);
    assert_eq!(
        client.try_transfer_batch(&owner, &ids, &to),
        Err(Ok(Error::TransfersFrozen))
    );
    for id in ids.iter() {
        assert_eq!(client.owner_of(&id), owner);
    }
}

#[test]
fn transfer_batch_works_just_before_the_freeze_window() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let to = Address::generate(&env);
    let ids = two_tickets(&env, &client, &organizer, &owner);

    env.ledger().set_timestamp(9_899);
    client.transfer_batch(&owner, &ids, &to);
    for id in ids.iter() {
        assert_eq!(client.owner_of(&id), to);
    }
}

/// Routing through the single-transfer helper also brings in the cancelled
/// event check that the old batch loop skipped.
#[test]
fn transfer_batch_is_rejected_for_a_cancelled_event() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let owner = Address::generate(&env);
    let to = Address::generate(&env);
    let ids = two_tickets(&env, &client, &organizer, &owner);

    client.cancel_event(&organizer, &1);
    assert!(client.try_transfer_batch(&owner, &ids, &to).is_err());
    for id in ids.iter() {
        assert_eq!(client.owner_of(&id), owner);
    }
}
