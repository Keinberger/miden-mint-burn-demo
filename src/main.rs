//! End-to-end demo: creates a USDC faucet, a holder wallet, mints 100 USDC,
//! and burns all 100 USDC. Each step logs a Midenscan URL.
//!
//! Run with:
//!   cargo run --release

use anyhow::Result;
use miden_mint_burn_demo::{
    DemoAccounts, account_id_string, burn_tokens, create_faucet, create_wallet, load_accounts,
    mint_tokens, parse_account_id, save_accounts, setup_client,
};

/// 100 USDC in base units (6 decimals).
const DEMO_AMOUNT: u64 = 100 * 1_000_000;

#[tokio::main]
async fn main() -> Result<()> {
    println!("╔═══════════════════════════════════════════════════════════════╗");
    println!("║  Miden USDC mint/burn demo (testnet)                         ║");
    println!("╚═══════════════════════════════════════════════════════════════╝");

    let mut ctx = setup_client().await?;

    // Reuse existing accounts if `accounts.toml` is already present, so that
    // re-runs don't pollute the testnet with new faucets every time.
    let (faucet_id, wallet_id) = if let Ok(existing) = load_accounts() {
        println!();
        println!("Reusing accounts from ./accounts.toml:");
        println!("  faucet: {}", existing.faucet_id);
        println!("  wallet: {}", existing.wallet_id);
        (
            parse_account_id(&existing.faucet_id)?,
            parse_account_id(&existing.wallet_id)?,
        )
    } else {
        let faucet = create_faucet(&mut ctx).await?;
        let wallet = create_wallet(&mut ctx).await?;
        let ids = DemoAccounts {
            faucet_id: account_id_string(faucet.id()),
            wallet_id: account_id_string(wallet.id()),
        };
        save_accounts(&ids)?;
        println!();
        println!("  saved accounts.toml for reuse by the `mint` / `burn` binaries");
        (faucet.id(), wallet.id())
    };

    // Mint 100 USDC
    mint_tokens(&mut ctx, faucet_id, wallet_id, DEMO_AMOUNT).await?;

    // Burn 100 USDC
    burn_tokens(&mut ctx, faucet_id, wallet_id, DEMO_AMOUNT).await?;

    println!();
    println!("━━━ Demo complete ━━━");
    println!("  Verify the faucet on Midenscan:");
    println!(
        "  https://testnet.midenscan.com/account/{}",
        account_id_string(faucet_id)
    );

    Ok(())
}
