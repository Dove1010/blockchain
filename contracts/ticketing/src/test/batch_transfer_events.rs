//! Tests for batch transfer events (Issue #460).

use super::*;
use soroban_sdk::testutils::Events as _;
use soroban_sdk::Event as _;

fn transferred_count(
    env: &Env,
    client: &TicketingContractClient,
    ticket_id: u64,
    from: &Address,
    to: &Address,
) -> usize {
    let expected = TicketTransferred {
        ticket_id,
        from: from.clone(),
        to: to.clone(),
    }
    .to_xdr(env, &client.address);
    env.events()
        .all()
        .events()
        .iter()
        .filter(|event| **event == expected)
        .count()
}

#[test]
fn transfer_batch_emits_ticket_transferred_events() {
    // Issue #460: transfer_batch should emit one TicketTransferred event per ticket.
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);

    let owner = Address::generate(&env);
    let recipient = Address::generate(&env);

    // Issue 3 tickets to the owner
    let ticket_id_1 = issue_sample_ticket(&env, &client, &organizer, 1, &owner, 1_000);
    let ticket_id_2 = issue_sample_ticket(&env, &client, &organizer, 1, &owner, 1_000);
    let ticket_id_3 = issue_sample_ticket(&env, &client, &organizer, 1, &owner, 1_000);

    let ticket_ids = soroban_sdk::vec![&env, ticket_id_1, ticket_id_2, ticket_id_3];

    // Transfer batch
    client.transfer_batch(&owner, &ticket_ids, &recipient);

    // Should have 3 TicketTransferred events (one per ticket)
    assert_eq!(
        transferred_count(&env, &client, ticket_id_1, &owner, &recipient),
        1
    );
    assert_eq!(
        transferred_count(&env, &client, ticket_id_2, &owner, &recipient),
        1
    );
    assert_eq!(
        transferred_count(&env, &client, ticket_id_3, &owner, &recipient),
        1
    );
}

#[test]
fn transfer_batch_with_single_ticket_emits_one_event() {
    // Test that a batch transfer of 1 ticket emits 1 event.
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);

    let owner = Address::generate(&env);
    let recipient = Address::generate(&env);

    let ticket_id = issue_sample_ticket(&env, &client, &organizer, 1, &owner, 1_000);
    let ticket_ids = soroban_sdk::vec![&env, ticket_id];

    client.transfer_batch(&owner, &ticket_ids, &recipient);

    assert_eq!(
        transferred_count(&env, &client, ticket_id, &owner, &recipient),
        1
    );
}

#[test]
fn transfer_batch_events_match_individual_transfers() {
    // Issue #460: Batch transfers should emit the same events as individual transfers.
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);

    let owner1 = Address::generate(&env);
    let owner2 = Address::generate(&env);
    let recipient = Address::generate(&env);

    // Create tickets for individual transfers
    let ticket_id_1 = issue_sample_ticket(&env, &client, &organizer, 1, &owner1, 1_000);
    let ticket_id_2 = issue_sample_ticket(&env, &client, &organizer, 1, &owner1, 1_000);

    // Create tickets for batch transfer
    let ticket_id_3 = issue_sample_ticket(&env, &client, &organizer, 1, &owner2, 1_000);
    let ticket_id_4 = issue_sample_ticket(&env, &client, &organizer, 1, &owner2, 1_000);

    // Individual transfers
    client.transfer_ticket(&owner1, &ticket_id_1, &recipient);
    assert_eq!(
        transferred_count(&env, &client, ticket_id_1, &owner1, &recipient),
        1
    );
    client.transfer_ticket(&owner1, &ticket_id_2, &recipient);
    assert_eq!(
        transferred_count(&env, &client, ticket_id_2, &owner1, &recipient),
        1
    );

    // Batch transfer
    let ticket_ids = soroban_sdk::vec![&env, ticket_id_3, ticket_id_4];
    client.transfer_batch(&owner2, &ticket_ids, &recipient);
    assert_eq!(
        transferred_count(&env, &client, ticket_id_3, &owner2, &recipient),
        1
    );
    assert_eq!(
        transferred_count(&env, &client, ticket_id_4, &owner2, &recipient),
        1
    );

    // All tickets should be owned by recipient
    assert_eq!(client.get_ticket(&ticket_id_1).owner, recipient);
    assert_eq!(client.get_ticket(&ticket_id_2).owner, recipient);
    assert_eq!(client.get_ticket(&ticket_id_3).owner, recipient);
    assert_eq!(client.get_ticket(&ticket_id_4).owner, recipient);
}

#[test]
fn transfer_batch_with_large_batch_emits_all_events() {
    // Keep this below the test host's transaction footprint limit while
    // exercising event emission for a substantially sized batch.
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);

    let owner = Address::generate(&env);
    let recipient = Address::generate(&env);

    // Twenty tickets stay within the host's default 400-entry footprint and
    // 200-write transaction limits; MAX_BATCH_SIZE exceeds those host limits.
    let mut ticket_ids = soroban_sdk::Vec::new(&env);
    for _ in 0..20 {
        let ticket_id = issue_sample_ticket(&env, &client, &organizer, 1, &owner, 1_000);
        ticket_ids.push_back(ticket_id);
    }

    client.transfer_batch(&owner, &ticket_ids, &recipient);

    let events = env.events().all();
    assert_eq!(events.events().len(), 20);
    for ticket_id in ticket_ids.iter() {
        assert_eq!(
            transferred_count(&env, &client, ticket_id, &owner, &recipient),
            1
        );
    }
}
