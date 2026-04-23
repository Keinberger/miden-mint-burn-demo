//! Dedicated mint binary: mints 100 USDC into the demo wallet.
//!
//! - If `accounts.toml` already exists, the faucet + wallet are reused.
//! - Otherwise, a new faucet and wallet are created and persisted.
//!
//! Run with:
//!   cargo run --release --bin mint

use anyhow::Result;
use miden_mint_burn_demo::{
    DemoAccounts, account_id_string, create_faucet, create_wallet, load_accounts, mint_tokens,
    parse_account_id, save_accounts, setup_client,
};

/// 100 USDC in base units (6 decimals).
const DEMO_AMOUNT: u64 = 100 * 1_000_000;

#[tokio::main]
async fn main() -> Result<()> {
    println!("╔═══════════════════════════════════════════════════════════════╗");
    println!("║  Miden mint — minting 100 USDC into the demo wallet          ║");
    println!("╚═══════════════════════════════════════════════════════════════╝");

    let mut ctx = setup_client().await?;

    let (faucet_id, wallet_id) = match load_accounts() {
        Ok(existing) => {
            println!();
            println!("Reusing existing accounts from ./accounts.toml");
            println!("  faucet: {}", existing.faucet_id);
            println!("  wallet: {}", existing.wallet_id);
            (
                parse_account_id(&existing.faucet_id)?,
                parse_account_id(&existing.wallet_id)?,
            )
        }
        Err(_) => {
            println!();
            println!("No ./accounts.toml found — creating a fresh faucet and wallet.");
            let faucet = create_faucet(&mut ctx).await?;
            let wallet = create_wallet(&mut ctx).await?;
            let ids = DemoAccounts {
                faucet_id: account_id_string(faucet.id()),
                wallet_id: account_id_string(wallet.id()),
            };
            save_accounts(&ids)?;
            println!();
            println!("  saved accounts.toml (use `cargo run --bin burn` to burn these tokens)");
            (faucet.id(), wallet.id())
        }
    };

    mint_tokens(&mut ctx, faucet_id, wallet_id, DEMO_AMOUNT).await?;

    println!();
    println!("━━━ Mint complete ━━━");
    println!(
        "  wallet: https://testnet.midenscan.com/account/{}",
        account_id_string(wallet_id)
    );
    println!(
        "  faucet: https://testnet.midenscan.com/account/{}",
        account_id_string(faucet_id)
    );

    Ok(())
}
