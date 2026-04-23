//! Dedicated burn binary: burns 100 USDC from the demo wallet.
//!
//! Requires that `accounts.toml` already exists (created by the `mint` or main
//! binary) and that the wallet holds at least 100 USDC.
//!
//! Run with:
//!   cargo run --release --bin burn

use anyhow::{Context, Result, bail};
use miden_mint_burn_demo::{
    burn_tokens, load_accounts, parse_account_id, setup_client,
};

/// 100 USDC in base units (6 decimals).
const DEMO_AMOUNT: u64 = 100 * 1_000_000;

#[tokio::main]
async fn main() -> Result<()> {
    println!("╔═══════════════════════════════════════════════════════════════╗");
    println!("║  Miden burn — burning 100 USDC from the demo wallet          ║");
    println!("╚═══════════════════════════════════════════════════════════════╝");

    let accounts = load_accounts()
        .context("run `cargo run --release --bin mint` first to create accounts and mint tokens")?;

    let faucet_id = parse_account_id(&accounts.faucet_id)?;
    let wallet_id = parse_account_id(&accounts.wallet_id)?;

    println!();
    println!("Reusing accounts from ./accounts.toml:");
    println!("  faucet: {}", accounts.faucet_id);
    println!("  wallet: {}", accounts.wallet_id);

    let mut ctx = setup_client().await?;

    // Sync so the local balance view is fresh before checking.
    ctx.client.sync_state().await.context("sync_state failed")?;

    // Pre-check: confirm the wallet actually holds enough to burn.
    let wallet = ctx
        .client
        .get_account(wallet_id)
        .await
        .context("failed to look up wallet")?
        .ok_or_else(|| {
            anyhow::anyhow!("wallet not found in local store — did you run `cargo run --release --bin mint`?")
        })?;
    let balance = wallet.vault().get_balance(faucet_id).unwrap_or(0);
    if balance < DEMO_AMOUNT {
        bail!(
            "wallet balance ({} base units) is below {} base units required to burn — run `cargo run --release --bin mint` first",
            balance,
            DEMO_AMOUNT
        );
    }

    burn_tokens(&mut ctx, faucet_id, wallet_id, DEMO_AMOUNT).await?;

    println!();
    println!("━━━ Burn complete ━━━");

    Ok(())
}
