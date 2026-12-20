//! Escrowed offers on listed tickets (issue #106).
//!
//! An offer is escrowed when it is made. The owner it was made to can accept
//! it, which settles it like a resale purchase, or reject it. The buyer can
//! withdraw it at any time.

use super::*;

/// Lists a ticket for 1_000, its face value, and returns its id.
fn listed_ticket(
    env: &Env,
    client: &TicketingContractClient,
    organizer: &Address,
    seller: &Address,
) -> u64 {
    let ticket_id = issue_sample_ticket(env, client, organizer, 1, seller, 1_000);
    client.list_for_resale(seller, &ticket_id, &1_000, &None);
    ticket_id
}

#[test]
fn offer_is_escrowed_and_returned_when_the_buyer_withdraws_it() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    mint_tokens(&token_asset, &buyer, 900);
    let ticket_id = listed_ticket(&env, &client, &organizer, &seller);

    client.make_offer(&buyer, &ticket_id, &900);
    assert_eq!(token.balance(&buyer), 0);
    assert_eq!(token.balance(&client.address), 900);
    let offer = client.get_offer(&ticket_id, &buyer);
    assert_eq!(offer.amount, 900);
    assert_eq!(offer.seller, seller);

    client.cancel_offer(&buyer, &ticket_id, &buyer);
    assert_eq!(token.balance(&buyer), 900);
    assert_eq!(token.balance(&client.address), 0);
    assert_eq!(
        client.try_get_offer(&ticket_id, &buyer),
        Err(Ok(Error::OfferNotFound))
    );
}

#[test]
fn accepted_offer_transfers_the_ticket_and_settles_the_payments() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    mint_tokens(&token_asset, &buyer, 900);
    let ticket_id = listed_ticket(&env, &client, &organizer, &seller);

    client.make_offer(&buyer, &ticket_id, &900);
    client.accept_offer(&seller, &ticket_id, &buyer);

    assert_eq!(client.owner_of(&ticket_id), buyer);
    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.status, TicketStatus::Valid);
    assert_eq!(ticket.resale_price, 0);
    // The 5% royalty on the 900 offer goes to the organizer, the rest to the seller.
    assert_eq!(token.balance(&organizer), 45);
    assert_eq!(token.balance(&seller), 855);
    assert_eq!(token.balance(&client.address), 0);
    assert_eq!(
        client.try_get_offer(&ticket_id, &buyer),
        Err(Ok(Error::OfferNotFound))
    );
}

#[test]
fn offers_are_capped_at_the_resale_multiplier() {
    let (env, client, _token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1); // cap is 120% of face value
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    mint_tokens(&token_asset, &buyer, 2_000);
    let ticket_id = listed_ticket(&env, &client, &organizer, &seller);

    assert_eq!(
        client.try_make_offer(&buyer, &ticket_id, &1_201),
        Err(Ok(Error::ResalePriceExceedsCap))
    );
    client.make_offer(&buyer, &ticket_id, &1_200);
}

#[test]
fn offer_on_a_ticket_that_is_not_listed_is_rejected() {
    let (env, client, _token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    mint_tokens(&token_asset, &buyer, 900);
    let ticket_id = issue_sample_ticket(&env, &client, &organizer, 1, &seller, 1_000);

    assert_eq!(
        client.try_make_offer(&buyer, &ticket_id, &900),
        Err(Ok(Error::NotForResale))
    );
}

#[test]
fn buyer_cannot_hold_two_open_offers_on_one_ticket() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    mint_tokens(&token_asset, &buyer, 1_800);
    let ticket_id = listed_ticket(&env, &client, &organizer, &seller);

    client.make_offer(&buyer, &ticket_id, &900);
    assert_eq!(
        client.try_make_offer(&buyer, &ticket_id, &950),
        Err(Ok(Error::OfferAlreadyExists))
    );
    // The rejected second offer took no funds.
    assert_eq!(token.balance(&client.address), 900);
}

#[test]
fn owner_can_reject_an_offer_and_the_buyer_is_refunded() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    mint_tokens(&token_asset, &buyer, 900);
    let ticket_id = listed_ticket(&env, &client, &organizer, &seller);
    client.make_offer(&buyer, &ticket_id, &900);

    client.cancel_offer(&seller, &ticket_id, &buyer);

    assert_eq!(token.balance(&buyer), 900);
    assert_eq!(token.balance(&client.address), 0);
    assert_eq!(client.owner_of(&ticket_id), seller);
}

#[test]
fn a_stranger_cannot_accept_or_cancel_someone_elses_offer() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    let stranger = Address::generate(&env);
    mint_tokens(&token_asset, &buyer, 900);
    let ticket_id = listed_ticket(&env, &client, &organizer, &seller);
    client.make_offer(&buyer, &ticket_id, &900);

    assert_eq!(
        client.try_cancel_offer(&stranger, &ticket_id, &buyer),
        Err(Ok(Error::NotOwner))
    );
    assert_eq!(
        client.try_accept_offer(&stranger, &ticket_id, &buyer),
        Err(Ok(Error::NotOwner))
    );
    assert_eq!(token.balance(&client.address), 900);
}

#[test]
fn accepting_a_missing_offer_is_rejected() {
    let (env, client, _token, _token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    let ticket_id = listed_ticket(&env, &client, &organizer, &seller);

    assert_eq!(
        client.try_accept_offer(&seller, &ticket_id, &buyer),
        Err(Ok(Error::OfferNotFound))
    );
}

#[test]
fn owner_cannot_make_an_offer_on_their_own_listing() {
    let (env, client, _token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    mint_tokens(&token_asset, &seller, 900);
    let ticket_id = listed_ticket(&env, &client, &organizer, &seller);

    assert_eq!(
        client.try_make_offer(&seller, &ticket_id, &900),
        Err(Ok(Error::SelfPurchase))
    );
}

#[test]
fn offer_cannot_be_accepted_after_the_ticket_changes_hands() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    let third = Address::generate(&env);
    mint_tokens(&token_asset, &buyer, 900);
    let ticket_id = listed_ticket(&env, &client, &organizer, &seller);
    client.make_offer(&buyer, &ticket_id, &900);

    // A direct transfer ends the seller's ownership, and with it the offer.
    client.transfer_ticket(&seller, &ticket_id, &third);

    assert_eq!(
        client.try_accept_offer(&third, &ticket_id, &buyer),
        Err(Ok(Error::NotOwner))
    );
    assert_eq!(
        client.try_accept_offer(&seller, &ticket_id, &buyer),
        Err(Ok(Error::NotOwner))
    );
    // The buyer can still withdraw the stale offer and recover the funds.
    client.cancel_offer(&buyer, &ticket_id, &buyer);
    assert_eq!(token.balance(&buyer), 900);
    assert_eq!(token.balance(&client.address), 0);
}

#[test]
fn make_offer_rejects_when_the_ticket_is_at_the_offer_cap() {
    let (env, client, _token, token_asset, admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let ticket_id = listed_ticket(&env, &client, &organizer, &seller);
    client.set_max_offers_per_ticket(&admin, &2);

    let b1 = Address::generate(&env);
    let b2 = Address::generate(&env);
    let b3 = Address::generate(&env);
    mint_tokens(&token_asset, &b1, 900);
    mint_tokens(&token_asset, &b2, 900);
    mint_tokens(&token_asset, &b3, 900);

    client.make_offer(&b1, &ticket_id, &900);
    client.make_offer(&b2, &ticket_id, &900);
    assert_eq!(client.offer_count(&ticket_id), 2);
    assert_eq!(
        client.try_make_offer(&b3, &ticket_id, &900),
        Err(Ok(Error::TooManyOffers))
    );
    assert_eq!(client.offer_count(&ticket_id), 2);
}

#[test]
fn cancelling_an_offer_frees_a_slot_under_the_cap() {
    let (env, client, _token, token_asset, admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let ticket_id = listed_ticket(&env, &client, &organizer, &seller);
    client.set_max_offers_per_ticket(&admin, &1);

    let b1 = Address::generate(&env);
    let b2 = Address::generate(&env);
    mint_tokens(&token_asset, &b1, 900);
    mint_tokens(&token_asset, &b2, 900);

    client.make_offer(&b1, &ticket_id, &900);
    assert_eq!(
        client.try_make_offer(&b2, &ticket_id, &900),
        Err(Ok(Error::TooManyOffers))
    );
    client.cancel_offer(&b1, &ticket_id, &b1);
    assert_eq!(client.offer_count(&ticket_id), 0);
    client.make_offer(&b2, &ticket_id, &900);
    assert_eq!(client.offer_count(&ticket_id), 1);
}

#[test]
fn accepting_an_offer_frees_a_slot_under_the_cap() {
    let (env, client, _token, token_asset, admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let ticket_id = listed_ticket(&env, &client, &organizer, &seller);
    client.set_max_offers_per_ticket(&admin, &1);

    let b1 = Address::generate(&env);
    let b2 = Address::generate(&env);
    mint_tokens(&token_asset, &b1, 900);
    mint_tokens(&token_asset, &b2, 900);

    client.make_offer(&b1, &ticket_id, &900);
    assert_eq!(
        client.try_make_offer(&b2, &ticket_id, &900),
        Err(Ok(Error::TooManyOffers))
    );
    client.accept_offer(&seller, &ticket_id, &b1);
    assert_eq!(client.offer_count(&ticket_id), 0);
    assert_eq!(client.owner_of(&ticket_id), b1);
}

#[test]
fn max_offers_per_ticket_defaults_and_is_admin_configurable() {
    let (env, client, _token, _token_asset, admin, _organizer) = setup();
    assert_eq!(client.max_offers_per_ticket(), MAX_OFFERS_PER_TICKET);

    client.set_max_offers_per_ticket(&admin, &3);
    assert_eq!(client.max_offers_per_ticket(), 3);

    assert_eq!(
        client.try_set_max_offers_per_ticket(&admin, &0),
        Err(Ok(Error::InvalidOfferLimit))
    );
    let stranger = Address::generate(&env);
    assert_eq!(
        client.try_set_max_offers_per_ticket(&stranger, &5),
        Err(Ok(Error::NotAdmin))
    );
}

// ── Issue #707: cancel_offer from both sides ─────────────────────────────────

/// Counts exact `OfferCancelled` events in the last invocation, compared as
/// XDR like the other event tests (see `listing_events.rs`).
fn offer_cancelled_events(
    env: &Env,
    client: &TicketingContractClient,
    ticket_id: u64,
    buyer: &Address,
    amount: i128,
) -> usize {
    use soroban_sdk::testutils::Events as _;
    use soroban_sdk::Event as _;
    let expected = OfferCancelled {
        ticket_id,
        buyer: buyer.clone(),
        amount,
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
fn buyer_withdrawing_an_offer_is_refunded_and_publishes_offer_cancelled() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    mint_tokens(&token_asset, &buyer, 900);
    let ticket_id = listed_ticket(&env, &client, &organizer, &seller);
    client.make_offer(&buyer, &ticket_id, &900);
    assert_eq!(client.offer_count(&ticket_id), 1);

    client.cancel_offer(&buyer, &ticket_id, &buyer);

    assert_eq!(offer_cancelled_events(&env, &client, ticket_id, &buyer, 900), 1);
    assert_eq!(token.balance(&buyer), 900);
    assert_eq!(token.balance(&client.address), 0);
    assert_eq!(client.offer_count(&ticket_id), 0);
    assert_eq!(
        client.try_get_offer(&ticket_id, &buyer),
        Err(Ok(Error::OfferNotFound))
    );
    // The listing itself is untouched.
    assert_eq!(client.get_ticket(&ticket_id).status, TicketStatus::Resale);
}

#[test]
fn seller_rejecting_an_offer_refunds_the_buyer_and_publishes_offer_cancelled() {
    let (env, client, token, token_asset, _admin, organizer) = setup();
    make_event(&env, &client, &organizer, 1);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    mint_tokens(&token_asset, &buyer, 900);
    let ticket_id = listed_ticket(&env, &client, &organizer, &seller);
    client.make_offer(&buyer, &ticket_id, &900);

    client.cancel_offer(&seller, &ticket_id, &buyer);

    assert_eq!(offer_cancelled_events(&env, &client, ticket_id, &buyer, 900), 1);
    // The refund goes to the buyer, never to the seller who rejected it.
    assert_eq!(token.balance(&buyer), 900);
    assert_eq!(token.balance(&seller), 0);
    assert_eq!(token.balance(&client.address), 0);
    assert_eq!(client.offer_count(&ticket_id), 0);
    assert_eq!(client.owner_of(&ticket_id), seller);
}
