//! Shared helpers for the Miden USDC mint/burn demo.
//!
//! This library provides:
//! - `setup_client`: build a miden-client against testnet with a local SQLite store + keystore.
//! - `create_faucet` / `create_wallet`: account creation wrappers using v0.14 APIs.
//! - `mint_tokens` / `burn_tokens`: end-to-end mint and burn flows with sync-and-wait.
//! - Logging helpers that print Midenscan explorer URLs for every tx and account.
//! - Persistence: `save_accounts` / `load_accounts` so the `mint` and `burn` binaries
//!   can share the same faucet + wallet across separate runs.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use miden_client::account::{
    Account, AccountBuilder, AccountId, AccountStorageMode, AccountType, NetworkId,
    component::BasicWallet,
};
use miden_client::asset::{FungibleAsset, TokenSymbol};
use miden_client::auth::{AuthSchemeId, AuthSecretKey, AuthSingleSig};
use miden_client::builder::ClientBuilder;
use miden_client::keystore::{FilesystemKeyStore, Keystore};
use miden_client::note::{Note, NoteAttachment, NoteType};
use miden_client::rpc::{Endpoint, GrpcClient};
use miden_client::store::TransactionFilter;
use miden_client::transaction::{TransactionId, TransactionRequestBuilder, TransactionStatus};
use miden_client::{Client, Felt};
use miden_client_sqlite_store::ClientBuilderSqliteExt;
use miden_standards::AuthMethod;
use miden_standards::account::faucets::create_basic_fungible_faucet;
use miden_standards::note::BurnNote;
use rand::RngCore;
use serde::{Deserialize, Serialize};

/// Number of decimal places for the demo USDC token (matches real-world USDC).
pub const USDC_DECIMALS: u8 = 6;

/// Name of the file that persists the faucet + wallet IDs across `mint` / `burn` runs.
pub const ACCOUNTS_FILE: &str = "accounts.toml";

/// Base URL of the Miden testnet explorer.
pub const TESTNET_EXPLORER: &str = "https://testnet.midenscan.com";

/// Initialized miden-client context.
pub struct ClientCtx {
    /// The miden client. Mutable borrows are required for most operations.
    pub client: Client<FilesystemKeyStore>,
    /// Shared handle to the filesystem-backed keystore.
    pub keystore: Arc<FilesystemKeyStore>,
}

/// IDs of the demo faucet + wallet, persisted between runs in `accounts.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemoAccounts {
    /// bech32-encoded testnet account ID of the USDC faucet.
    pub faucet_id: String,
    /// bech32-encoded testnet account ID of the holder wallet.
    pub wallet_id: String,
}

// ---------------------------------------------------------------------------
// Client setup
// ---------------------------------------------------------------------------

/// Builds a miden-client pointed at the public testnet with a local SQLite store
/// (`./store.sqlite3`) and filesystem keystore (`./keystore/`).
pub async fn setup_client() -> Result<ClientCtx> {
    log_section("Connecting to Miden testnet");

    let endpoint = Endpoint::testnet();
    let timeout_ms = 10_000;
    let rpc_client = Arc::new(GrpcClient::new(&endpoint, timeout_ms));

    let keystore_path = PathBuf::from("./keystore");
    let keystore = Arc::new(
        FilesystemKeyStore::new(keystore_path).context("failed to initialize keystore")?,
    );

    let store_path = PathBuf::from("./store.sqlite3");

    let mut client = ClientBuilder::new()
        .rpc(rpc_client)
        .sqlite_store(store_path)
        .authenticator(keystore.clone())
        .in_debug_mode(true.into())
        .build()
        .await
        .context("failed to build Miden client")?;

    println!("  rpc:      https://rpc.testnet.miden.io");
    println!("  store:    ./store.sqlite3");
    println!("  keystore: ./keystore/");

    // Initial sync so the client has at least one block header before submitting
    // any transactions. Without this, a fresh store has no blocks and tx execution
    // fails with "block with number 0 not found".
    print!("  syncing...");
    client.sync_state().await.context("initial sync_state failed")?;
    println!(" done");

    Ok(ClientCtx { client, keystore })
}

// ---------------------------------------------------------------------------
// Account creation
// ---------------------------------------------------------------------------

/// Creates a new USDC fungible faucet (6 decimals, public storage) and registers it
/// with the client + keystore.
pub async fn create_faucet(ctx: &mut ClientCtx) -> Result<Account> {
    log_section("Creating USDC faucet");

    // Generate the faucet authentication keypair.
    let key = AuthSecretKey::new_falcon512_poseidon2_with_rng(ctx.client.rng());
    let pub_key_commitment = key.public_key().to_commitment();

    // Random init seed for account ID derivation.
    let mut init_seed = [0u8; 32];
    ctx.client.rng().fill_bytes(&mut init_seed);

    // USDC token config.
    let symbol = TokenSymbol::new("USDC").context("invalid token symbol")?;
    // Max supply: 1,000,000 USDC in base units (1e6 * 1e6).
    let max_supply = Felt::new(1_000_000_000_000);
    let auth_method = AuthMethod::SingleSig {
        approver: (pub_key_commitment, AuthSchemeId::Falcon512Poseidon2),
    };

    let faucet = create_basic_fungible_faucet(
        init_seed,
        symbol,
        USDC_DECIMALS,
        max_supply,
        AccountStorageMode::Public,
        auth_method,
    )
    .context("failed to create USDC faucet")?;

    ctx.client
        .add_account(&faucet, false)
        .await
        .context("failed to add faucet to client store")?;
    ctx.keystore
        .add_key(&key, faucet.id())
        .await
        .context("failed to add faucet key to keystore")?;

    log_account("USDC faucet", faucet.id());
    Ok(faucet)
}

/// Creates a new basic wallet account (private storage) and registers it with the
/// client + keystore.
pub async fn create_wallet(ctx: &mut ClientCtx) -> Result<Account> {
    log_section("Creating holder wallet");

    let key = AuthSecretKey::new_falcon512_poseidon2_with_rng(ctx.client.rng());
    let pub_key_commitment = key.public_key().to_commitment();

    let mut init_seed = [0u8; 32];
    ctx.client.rng().fill_bytes(&mut init_seed);

    let wallet = AccountBuilder::new(init_seed)
        .account_type(AccountType::RegularAccountImmutableCode)
        .storage_mode(AccountStorageMode::Private)
        .with_auth_component(AuthSingleSig::new(
            pub_key_commitment,
            AuthSchemeId::Falcon512Poseidon2,
        ))
        .with_component(BasicWallet)
        .build()
        .context("failed to build wallet")?;

    ctx.client
        .add_account(&wallet, false)
        .await
        .context("failed to add wallet to client store")?;
    ctx.keystore
        .add_key(&key, wallet.id())
        .await
        .context("failed to add wallet key to keystore")?;

    log_account("Holder wallet", wallet.id());
    Ok(wallet)
}

// ---------------------------------------------------------------------------
// Mint / burn flows
// ---------------------------------------------------------------------------

/// Mints `amount` (in base units) of the faucet's token to `wallet_id`.
///
/// Internally:
///   1. Faucet submits a mint tx that emits a P2ID note.
///   2. Wallet consumes the P2ID note to receive the asset.
pub async fn mint_tokens(
    ctx: &mut ClientCtx,
    faucet_id: AccountId,
    wallet_id: AccountId,
    amount: u64,
) -> Result<()> {
    let display = display_amount(amount);
    log_section(&format!("Minting {display} USDC ({amount} base units)"));

    // Build the mint request.
    let asset = FungibleAsset::new(faucet_id, amount).context("invalid mint amount")?;
    let mint_request = TransactionRequestBuilder::new()
        .build_mint_fungible_asset(asset, wallet_id, NoteType::Public, ctx.client.rng())
        .context("failed to build mint request")?;

    // Capture the expected output note so we can consume it from the wallet.
    let mint_note: Note = mint_request
        .expected_output_own_notes()
        .into_iter()
        .next()
        .context("mint request produced no output note")?;

    // Faucet submits the mint.
    let tx_id = ctx
        .client
        .submit_new_transaction(faucet_id, mint_request)
        .await
        .context("failed to submit mint tx")?;
    log_tx("Step 1: faucet issues P2ID mint note", tx_id);
    await_commitment(ctx, tx_id).await?;

    // Wallet consumes the P2ID note.
    let consume_request = TransactionRequestBuilder::new()
        .build_consume_notes(vec![mint_note])
        .context("failed to build consume request")?;
    let consume_tx_id = ctx
        .client
        .submit_new_transaction(wallet_id, consume_request)
        .await
        .context("failed to submit wallet consume tx")?;
    log_tx("Step 2: wallet consumes the mint note", consume_tx_id);
    await_commitment(ctx, consume_tx_id).await?;

    log_balance(ctx, wallet_id, faucet_id).await?;
    Ok(())
}

/// Burns `amount` (in base units) of the faucet's token from `wallet_id`.
///
/// Internally:
///   1. Wallet creates a BurnNote holding the assets and submits a tx that emits it.
///   2. Faucet consumes the BurnNote to destroy the supply.
pub async fn burn_tokens(
    ctx: &mut ClientCtx,
    faucet_id: AccountId,
    wallet_id: AccountId,
    amount: u64,
) -> Result<()> {
    let display = display_amount(amount);
    log_section(&format!("Burning {display} USDC ({amount} base units)"));

    // Build the burn note: wallet is the sender, faucet is the consumer.
    let asset = FungibleAsset::new(faucet_id, amount).context("invalid burn amount")?;
    let burn_note = BurnNote::create(
        wallet_id,
        faucet_id,
        asset.into(),
        NoteAttachment::default(),
        ctx.client.rng(),
    )
    .context("failed to create burn note")?;

    // Wallet emits the burn note.
    let wallet_request = TransactionRequestBuilder::new()
        .own_output_notes(vec![burn_note.clone()])
        .build()
        .context("failed to build wallet burn request")?;
    let wallet_tx_id = ctx
        .client
        .submit_new_transaction(wallet_id, wallet_request)
        .await
        .context("failed to submit wallet burn tx")?;
    log_tx("Step 1: wallet emits burn note", wallet_tx_id);
    await_commitment(ctx, wallet_tx_id).await?;

    // Faucet consumes the burn note to destroy the tokens.
    let faucet_request = TransactionRequestBuilder::new()
        .build_consume_notes(vec![burn_note])
        .context("failed to build faucet burn-consume request")?;
    let faucet_tx_id = ctx
        .client
        .submit_new_transaction(faucet_id, faucet_request)
        .await
        .context("failed to submit faucet burn-consume tx")?;
    log_tx("Step 2: faucet consumes burn note (supply destroyed)", faucet_tx_id);
    await_commitment(ctx, faucet_tx_id).await?;

    log_balance(ctx, wallet_id, faucet_id).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Transaction waiting / balance reading
// ---------------------------------------------------------------------------

/// Polls the network until the given transaction is committed or discarded.
pub async fn await_commitment(ctx: &mut ClientCtx, tx_id: TransactionId) -> Result<()> {
    let mut attempts = 0u32;
    loop {
        ctx.client.sync_state().await.context("sync_state failed")?;
        let records = ctx
            .client
            .get_transactions(TransactionFilter::Ids(vec![tx_id]))
            .await
            .context("get_transactions failed")?;

        if let Some(record) = records.into_iter().next() {
            match record.status {
                TransactionStatus::Committed { block_number, .. } => {
                    println!("    ↳ committed at block {}", block_number.as_u32());
                    return Ok(());
                }
                TransactionStatus::Pending => {
                    // keep polling
                }
                TransactionStatus::Discarded(cause) => {
                    bail!(
                        "transaction {} was discarded: {:?}",
                        tx_id.to_hex(),
                        cause
                    );
                }
            }
        }

        attempts += 1;
        if attempts.is_multiple_of(20) {
            println!(
                "    ↳ still waiting for {} ({} polls, ~{}s)",
                tx_id.to_hex(),
                attempts,
                attempts / 2
            );
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// Logs the USDC balance of `wallet_id` for the given faucet.
pub async fn log_balance(
    ctx: &ClientCtx,
    wallet_id: AccountId,
    faucet_id: AccountId,
) -> Result<()> {
    let account = ctx
        .client
        .get_account(wallet_id)
        .await
        .context("failed to query wallet account")?
        .ok_or_else(|| anyhow!("wallet account not found in store"))?;
    let base = account.vault().get_balance(faucet_id).unwrap_or(0);
    let display = display_amount(base);
    println!("    wallet USDC balance: {display} ({base} base units)");
    Ok(())
}

// ---------------------------------------------------------------------------
// Persistence
// ---------------------------------------------------------------------------

/// Reads the persisted faucet + wallet IDs from `./accounts.toml`.
pub fn load_accounts() -> Result<DemoAccounts> {
    let path = PathBuf::from(ACCOUNTS_FILE);
    if !path.exists() {
        bail!(
            "{ACCOUNTS_FILE} not found. Run `cargo run --release` or `cargo run --release --bin mint` first to create accounts."
        );
    }
    let raw = std::fs::read_to_string(&path).context("failed to read accounts.toml")?;
    toml::from_str(&raw).context("failed to parse accounts.toml")
}

/// Writes the faucet + wallet IDs to `./accounts.toml`.
pub fn save_accounts(accounts: &DemoAccounts) -> Result<()> {
    let raw = toml::to_string_pretty(accounts).context("failed to serialize accounts.toml")?;
    std::fs::write(ACCOUNTS_FILE, raw).context("failed to write accounts.toml")?;
    Ok(())
}

/// Encodes an account ID as a testnet bech32 string, matching the format used by Midenscan.
pub fn account_id_string(id: AccountId) -> String {
    id.to_bech32(NetworkId::Testnet)
}

/// Parses a bech32 or hex account ID string.
pub fn parse_account_id(s: &str) -> Result<AccountId> {
    if let Ok((_, id)) = AccountId::from_bech32(s) {
        return Ok(id);
    }
    AccountId::from_hex(s).context("failed to parse account id (expected bech32 or hex)")
}

/// Converts a base-unit amount to a human-readable USDC string (e.g. "100.000000").
pub fn display_amount(base_units: u64) -> String {
    let factor = 10u64.pow(USDC_DECIMALS as u32);
    let whole = base_units / factor;
    let frac = base_units % factor;
    format!("{whole}.{frac:0>6}")
}

// ---------------------------------------------------------------------------
// Logging helpers
// ---------------------------------------------------------------------------

/// Prints a section header.
pub fn log_section(title: &str) {
    println!();
    println!("━━━ {title} ━━━");
}

/// Prints a transaction step with its ID and Midenscan explorer URL.
pub fn log_tx(action: &str, tx_id: TransactionId) {
    let hex = tx_id.to_hex();
    println!("  {action}");
    println!("    tx:       {hex}");
    println!("    explorer: {TESTNET_EXPLORER}/tx/{hex}");
}

/// Prints an account ID with its bech32 representation and Midenscan explorer URL.
pub fn log_account(label: &str, id: AccountId) {
    let bech32 = account_id_string(id);
    println!("  {label}:");
    println!("    id:       {bech32}");
    println!("    explorer: {TESTNET_EXPLORER}/account/{bech32}");
}
