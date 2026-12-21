//! Read-only entry points remain callable while the contract is paused.

use soroban_sdk::{testutils::Address as _, token::StellarAssetClient, Address, Env, String};
use stellar_tickets_ticketing::{
    EventParams, TicketStatus, TicketingContract, TicketingContractClient,
};

const TICKET_URI: &str = "ipfs://bafybeigdyrzt/paused-ticket.json";

#[test]
fn read_paths_succeed_while_paused() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let organizer = Address::generate(&env);

    let token_admin = Address::generate(&env);
    let token_contract = env.register_stellar_asset_contract_v2(token_admin);
    let _token_asset = StellarAssetClient::new(&env, &token_contract.address());

    let contract_id = env.register(TicketingContract, ());
    let client = TicketingContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_contract.address());
    client.approve_organizer(&admin, &organizer);

    client.create_event(
        &organizer,
        &1,
        &EventParams {
            name: String::from_str(&env, "Radiohead Live"),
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

    let owner = Address::generate(&env);
    let uri = String::from_str(&env, TICKET_URI);
    let ticket_id = client.issue_ticket_with_metadata(
        &organizer,
        &1,
        &owner,
        &String::from_str(&env, "GA"),
        &String::from_str(&env, "A1"),
        &1_000i128,
        &Some(uri.clone()),
    );

    client.pause(&admin);

    let event = client.get_event(&1);
    assert_eq!(event.organizer, organizer);
    assert_eq!(event.tickets_issued, 1);

    let ticket = client.get_ticket(&ticket_id);
    assert_eq!(ticket.event_id, 1);
    assert_eq!(ticket.owner, owner);
    assert_eq!(ticket.status, TicketStatus::Valid);

    assert_eq!(client.balance(&owner), 1);
    assert_eq!(client.owner_of(&ticket_id), owner);
    assert_eq!(client.token_uri(&ticket_id), uri);
    assert!(client.is_paused());
    assert_eq!(
        client.version(),
        String::from_str(&env, env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(client.total_tickets(), 1);
    assert_eq!(client.active_supply(&1), 1);
}
