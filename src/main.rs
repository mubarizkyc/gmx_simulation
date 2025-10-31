#![allow(warnings)]
pub mod store_utils;

use anchor_lang::AnchorSerialize;
use anyhow::{Error, Result};
use litesvm::LiteSVM;
use solana_client::nonblocking::rpc_client;
use solana_client::rpc_client::RpcClient;
use solana_sdk::instruction::{AccountMeta, Instruction};
use solana_sdk::signer::Signer;
use solana_sdk::sysvar::last_restart_slot::LastRestartSlot;
use solana_sdk::{account, pubkey};
use solana_sdk::{
    account::Account,
    message::{VersionedMessage, v0::Message},
    program_pack::Pack,
    pubkey::Pubkey,
    signature::Keypair,
    signer::EncodableKey,
    sysvar::clock::Clock,
    transaction::VersionedTransaction,
};
use solana_system_interface::program::id as sys_program_id;
use spl_associated_token_account::get_associated_token_address;
use spl_associated_token_account::get_associated_token_address_with_program_id;
use spl_token::state::Account as TokenAccount;
use store_utils::*;
const GMSOL_STORE_PROGRAM_ID: Pubkey = pubkey!("Gmso1uvJnLbawvw7yezdfCDcPydwW2s2iqG3w6MDucLo");
const STORE: Pubkey = pubkey!("CTDLvGGXnoxvqLyTpGzdGLg9pD6JexKxKXSV8tqqo8bN");
const TOKEN: Pubkey = pubkey!("xiLDzynfr7JEoYinAEunZtdz9ubjVAqa5Ap7gJ9y43L"); //SOL/USD[WSOL-WSOL]"
const WSOL: Pubkey = pubkey!("So11111111111111111111111111111111111111112");
const USDC: Pubkey = pubkey!("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v");
const ATP_ID: Pubkey = pubkey!("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL");
const EVENT_AUTH: Pubkey = pubkey!("8a4wJ2bMiH6XWDZ7biTnejkss8VG7GMwd9Mg6F5fDfHF");

pub fn get_dummy_token_account(
    svm: &LiteSVM,
    owner: Pubkey,
    mint: Pubkey,
    token_program: Pubkey,
) -> Result<Account, Error> {
    let token_account = TokenAccount {
        mint,
        owner,
        amount: 10_000_000_000,
        delegate: None.into(),
        state: spl_token::state::AccountState::Initialized,
        is_native: None.into(),
        delegated_amount: 0,
        close_authority: None.into(),
    };

    let mut data = vec![0; TokenAccount::LEN];
    TokenAccount::pack(token_account, &mut data)?;

    Ok(Account {
        lamports: svm.minimum_balance_for_rent_exemption(TokenAccount::LEN),
        data,
        owner: token_program,
        executable: false,
        rent_epoch: 0,
    })
}
/// Inserts a list of accounts into the LiteSVM environment.
pub fn hydrate_svm(litesvm: &mut LiteSVM, accounts: Vec<(Pubkey, Account)>) {
    for (addr, acc) in accounts {
        litesvm.set_account(addr, acc).unwrap();
    }
}

pub fn fetch_market_accounts(
    addresses: Vec<Pubkey>,
    rpc_client: &RpcClient,
) -> Vec<(Pubkey, Account)> {
    let mut accounts: Vec<(Pubkey, Account)> = Vec::new();
    let base_accounts = rpc_client.get_multiple_accounts(&addresses).unwrap();

    for (i, acc_opt) in base_accounts.into_iter().enumerate() {
        if let Some(acc) = acc_opt {
            accounts.push((addresses[i], acc));
        }
    }
    accounts
}
/// Executes a transaction locally in the LiteSVM sandbox and prints the program logs.
pub fn execute_transaction(
    litesvm: &mut LiteSVM,
    accounts: Vec<AccountMeta>,
    data: Vec<u8>,
    payer: Keypair,
) {
    let ix = Instruction {
        program_id: GMSOL_STORE_PROGRAM_ID,
        accounts,
        data,
    };

    let message =
        Message::try_compile(&payer.pubkey(), &[ix], &[], litesvm.latest_blockhash()).unwrap();
    let tx = VersionedTransaction::try_new(VersionedMessage::V0(message), &[payer]).unwrap();

    litesvm.set_sysvar::<LastRestartSlot>(&LastRestartSlot {
        last_restart_slot: (246464040),
    });

    let result = litesvm.send_transaction(tx).unwrap();
    println!("{:#?}", result.logs);
}
fn main() {
    let rpc = RpcClient::new("https://api.mainnet-beta.solana.com");
    let mut litesvm = LiteSVM::new();

    litesvm.add_program_from_file(GMSOL_STORE_PROGRAM_ID, "artifacts/store.so");
    let payer = Keypair::new();
    litesvm.airdrop(&payer.pubkey(), 10_000_000_000);

    //wsol ata for payer
    litesvm.set_account(
        get_associated_token_address(&payer.pubkey(), &WSOL),
        get_dummy_token_account(&litesvm, payer.pubkey(), WSOL, spl_token::id()).unwrap(),
    );
    let user = find_user_address(&STORE, &payer.pubkey(), &GMSOL_STORE_PROGRAM_ID).0;
    let market = find_market_address(&STORE, &TOKEN, &GMSOL_STORE_PROGRAM_ID).0;
    println!("market {}", market);
    let position = find_position_address(
        &STORE,
        &payer.pubkey(),
        &TOKEN,
        &WSOL,
        false, //is)long=false
        &GMSOL_STORE_PROGRAM_ID,
    )
    .0;

    hydrate_svm(&mut litesvm, fetch_market_accounts(vec![STORE], &rpc));
    //prepare user
    execute_transaction(
        &mut litesvm,
        vec![
            AccountMeta::new(payer.pubkey(), true),
            AccountMeta::new_readonly(STORE, false),
            AccountMeta::new(user, false),
            AccountMeta::new_readonly(sys_program_id(), false),
        ],
        [190, 173, 143, 193, 139, 80, 231, 133].to_vec(),
        payer.insecure_clone(),
    );
    let nonce = &generate_nonce();
    let order_address = find_order_address(
        &STORE,
        &payer.pubkey().clone(),
        nonce,
        &GMSOL_STORE_PROGRAM_ID,
    )
    .0;
    let order = CreateOrderParams {
        kind: OrderKind::MarketIncrease,
        decrease_position_swap_type: None,
        execution_lamports: 3_00_000, //no fee to keeper
        swap_path_length: 0,
        initial_collateral_delta_amount: 8_000_000_000, //8sol
        size_delta_value: 80_000_000_000,               //80 wsol
        is_long: false,                                 // <-- SHORT position
        is_collateral_long: false,
        min_output: None,                  // no swap output check
        trigger_price: None,               // immediate execution
        acceptable_price: None,            //
        should_unwrap_native_token: false, // keep wrapped form
        valid_from_ts: None,
    };
    let mut data = Vec::new();
    data.extend_from_slice(&[178, 215, 55, 90, 137, 15, 108, 15]);
    data.extend_from_slice(&order.try_to_vec().unwrap());
    hydrate_svm(
        &mut litesvm,
        fetch_market_accounts(vec![market, STORE], &rpc),
    );

    //prepare_position
    execute_transaction(
        &mut litesvm,
        vec![
            AccountMeta::new(payer.pubkey(), true),
            AccountMeta::new_readonly(STORE, false),
            AccountMeta::new(market, false),
            AccountMeta::new(position, false),
            AccountMeta::new_readonly(sys_program_id(), false),
        ],
        data,
        payer.insecure_clone(),
    );
    //create order v2
    data = Vec::new();
    data.extend_from_slice(&[200, 157, 3, 182, 3, 164, 162, 240]);
    data.extend_from_slice(nonce);
    data.extend_from_slice(&order.try_to_vec().unwrap());
    data.push(0);

    hydrate_svm(
        &mut litesvm,
        fetch_market_accounts(
            vec![STORE, WSOL, USDC, market, order_address, EVENT_AUTH],
            &rpc,
        ),
    );

    litesvm.set_account(
        get_associated_token_address(&order_address, &WSOL),
        get_dummy_token_account(&litesvm, order_address, WSOL, spl_token::id()).unwrap(),
    );

    execute_transaction(
        &mut litesvm,
        vec![
            AccountMeta::new(payer.pubkey(), true),  // owner
            AccountMeta::new(payer.pubkey(), true),  // receiver
            AccountMeta::new_readonly(STORE, false), // store
            AccountMeta::new(market, false),         // market
            AccountMeta::new(user, false),           // user
            AccountMeta::new(order_address, false),  // order
            AccountMeta::new(position, false),       // position
            // tokens
            AccountMeta::new_readonly(WSOL, false), // initial collateral token
            AccountMeta::new_readonly(WSOL, false), // final output token
            AccountMeta::new_readonly(WSOL, false), // long token
            AccountMeta::new_readonly(WSOL, false), // short token
            // escrows
            AccountMeta::new_readonly(get_associated_token_address(&order_address, &WSOL), false), // initial collateral token escrow
            AccountMeta::new(get_associated_token_address(&order_address, &WSOL), false), // final output token escrow
            AccountMeta::new(get_associated_token_address(&order_address, &WSOL), false), // long token escrow
            AccountMeta::new(get_associated_token_address(&order_address, &WSOL), false), // short token escrow
            // user's source collateral ATA
            AccountMeta::new(get_associated_token_address(&payer.pubkey(), &WSOL), false),
            // programs
            AccountMeta::new_readonly(sys_program_id(), false),
            AccountMeta::new_readonly(spl_token::id(), false),
            AccountMeta::new_readonly(ATP_ID, false),
            // callback & event auth
            AccountMeta::new_readonly(GMSOL_STORE_PROGRAM_ID, false), // callback auth
            AccountMeta::new_readonly(GMSOL_STORE_PROGRAM_ID, false), // callback program
            AccountMeta::new_readonly(GMSOL_STORE_PROGRAM_ID, false), // callback shared data account
            AccountMeta::new_readonly(GMSOL_STORE_PROGRAM_ID, false), // callback partitioned data account
            AccountMeta::new_readonly(EVENT_AUTH, false),
            AccountMeta::new_readonly(GMSOL_STORE_PROGRAM_ID, false),
        ],
        data,
        payer,
    );
}
