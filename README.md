# Miden USDC Mint/Burn Demo

A minimal Rust demo that creates a USDC fungible faucet on **Miden testnet**, mints
100 USDC to a user wallet, then burns all 100 USDC. Every transaction is executed,
proven client-side, and submitted against the real Miden testnet, with live links
to [Midenscan](https://testnet.midenscan.com) for each step.

The repo uses only the `miden-client` and `miden-standards` Rust SDKs (v0.14). No
custom smart contracts, no MASM, no Rust compiler toolchain required.

## What this demo shows

**1. Native fungible tokens at the protocol level.**
The USDC faucet is a standard Miden account type (`BasicFungibleFaucet`), created
with a one-line helper (`create_basic_fungible_faucet`). Metadata (symbol,
decimals, max supply) is stored natively in the account; no ERC-20-style contract
to deploy or audit.

**2. Client-side execution and proving.**
The `miden-client` executes transactions locally (in the same process as this
binary), generates a STARK proof, and submits only the proof + public state delta
to the network. This means:
- The network never sees the private state of the wallet (balance changes are
  committed via cryptographic commitments, not plaintext).
- Transaction execution is cheap for the network to verify because it just verifies
  a proof rather than replaying execution.

**3. Configurable privacy per account.**
In this demo:
- The **faucet** is `AccountStorageMode::Public` — its state (issuance, metadata)
  is mirrored on-chain so explorers like Midenscan can display it.
- The **wallet** is `AccountStorageMode::Private` — only a commitment to its state
  is on-chain. Nobody except the wallet holder can see its balance.

The same account type (fungible faucet / basic wallet) supports both modes; the
choice is made at account creation.

**4. Mint as a P2ID note.**
Minting doesn't write a "balance++" side effect. The faucet creates a Pay-to-ID
note (a note that can only be consumed by a specific account ID) carrying the
minted amount. The recipient wallet then consumes the note to receive the asset.
This is exactly the same primitive used for any transfer between accounts — mint
is just a transfer from the faucet to a user.

**5. Burn as a note consumed by the faucet.**
Burning works the other direction. The wallet creates a `BurnNote` that carries
the assets to destroy, and the faucet consumes it. The faucet's internal issuance
counter decreases; the tokens are gone. No special "burn" signature scheme, no
privileged caller — just the same note-based asset transfer primitive, with the
faucet as the recipient.

**6. Testnet-backed, reproducible.**
Every step runs against the real public testnet
(`https://rpc.testnet.miden.io`). All transactions are verifiable on
[Midenscan](https://testnet.midenscan.com) via the URLs the demo prints.

## Prerequisites

- **Rust** (stable, 1.80 or newer). Install via [rustup](https://rustup.rs).
- **Network access** to `https://rpc.testnet.miden.io`.
- That's it. No nightly, no wasm target, no external tooling.

## Quick start

Clone the repo, then from the repo root:

```bash
# One-shot: create faucet + wallet, mint 100 USDC, burn 100 USDC.
cargo run --release
```

The first run takes ~4-5 minutes to compile the miden-client dependency tree.
Subsequent runs are incremental (~1 minute or faster).

## Run the individual steps

The demo also exposes standalone `mint` and `burn` binaries:

```bash
# Mint 100 USDC. If accounts.toml doesn't exist, creates a fresh faucet + wallet.
# If it does, reuses them and mints another 100 USDC.
cargo run --release --bin mint

# Burn 100 USDC. Requires accounts.toml from a previous mint run.
cargo run --release --bin burn
```

Running `mint` multiple times mints additional 100 USDC each time to the same wallet.

## Reset state

The client's local state is persisted in three places:

- `store.sqlite3` — SQLite database of accounts, notes, and transaction history.
- `keystore/` — Falcon-512 secret keys for the faucet and wallet.
- `accounts.toml` — the faucet and wallet account IDs, for reuse across binaries.

To reset and start from scratch (new faucet, new wallet):

```bash
rm -rf store.sqlite3 store.sqlite3-journal keystore/ accounts.toml
```

## Sample output

```
━━━ Connecting to Miden testnet ━━━
  rpc:      https://rpc.testnet.miden.io
  store:    ./store.sqlite3
  keystore: ./keystore/
  syncing... done

━━━ Creating USDC faucet ━━━
  USDC faucet:
    id:       mtst1az9jmws6pr5kugryh86crp5u4v90w4gd
    explorer: https://testnet.midenscan.com/account/mtst1az9jmws6pr5kugryh86crp5u4v90w4gd

━━━ Creating holder wallet ━━━
  Holder wallet:
    id:       mtst1aretvyjyhs2cfqqwe98gdtm5agm42tme
    explorer: https://testnet.midenscan.com/account/mtst1aretvyjyhs2cfqqwe98gdtm5agm42tme

━━━ Minting 100.000000 USDC (100000000 base units) ━━━
  Step 1: faucet issues P2ID mint note
    tx:       0x19e409d7538409b5ecfbb928fc21caa88c495f5b594dda5fc52485cba0abf21f
    explorer: https://testnet.midenscan.com/tx/0x19e409d7538409b5ecfbb928fc21caa88c495f5b594dda5fc52485cba0abf21f
    ↳ committed at block 89033
  Step 2: wallet consumes the mint note
    tx:       0x1aa33b030134fbda6a6b1cc4b6eb1e4941567e9dd05fe25f6547415b8fae6bd3
    explorer: https://testnet.midenscan.com/tx/0x1aa33b030134fbda6a6b1cc4b6eb1e4941567e9dd05fe25f6547415b8fae6bd3
    ↳ committed at block 89035
    wallet USDC balance: 100.000000 (100000000 base units)

━━━ Burning 100.000000 USDC (100000000 base units) ━━━
  Step 1: wallet emits burn note
    tx:       0xc8bd655f0a88f02f9aab348acb7d0c67661bee650c3a5fc26e635bd662b7b71a
    explorer: https://testnet.midenscan.com/tx/0xc8bd655f0a88f02f9aab348acb7d0c67661bee650c3a5fc26e635bd662b7b71a
    ↳ committed at block 89037
  Step 2: faucet consumes burn note (supply destroyed)
    tx:       0xf6c07915b43dd7170430da1f33bc714f7c9cd654c7234548326202151b20655b
    explorer: https://testnet.midenscan.com/tx/0xf6c07915b43dd7170430da1f33bc714f7c9cd654c7234548326202151b20655b
    ↳ committed at block 89039
    wallet USDC balance: 0.000000 (0 base units)
```

## Repo layout

```
miden-mint-burn-demo/
├── Cargo.toml            # miden-client 0.14, miden-standards 0.14
├── Cargo.lock            # committed, pins transitive dep versions
├── .gitignore
├── README.md             # this file
└── src/
    ├── lib.rs            # shared helpers: client setup, account creation,
    │                     #                 mint/burn flows, logging, persistence
    ├── main.rs           # default binary: end-to-end demo
    └── bin/
        ├── mint.rs       # standalone mint binary
        └── burn.rs       # standalone burn binary
```

## Code walkthrough

The full flow lives in `src/lib.rs`. The four operations worth highlighting:

### Creating a fungible faucet

```rust
let auth_method = AuthMethod::SingleSig {
    approver: (pub_key_commitment, AuthSchemeId::Falcon512Poseidon2),
};
let faucet = create_basic_fungible_faucet(
    init_seed,
    TokenSymbol::new("USDC")?,
    USDC_DECIMALS,               // 6
    Felt::new(1_000_000_000_000), // 1M USDC max supply
    AccountStorageMode::Public,
    auth_method,
)?;
client.add_account(&faucet, false).await?;
```

Faucet authenticates with a Falcon-512 (post-quantum) signature. The `AuthSingleSigAcl`
component wired in by `create_basic_fungible_faucet` only requires a signature for
mint operations — consumption of burn notes is auto-authorized.

### Creating a basic wallet

```rust
let wallet = AccountBuilder::new(init_seed)
    .account_type(AccountType::RegularAccountImmutableCode)
    .storage_mode(AccountStorageMode::Private)
    .with_auth_component(AuthSingleSig::new(pub_key_commitment, AuthSchemeId::Falcon512Poseidon2))
    .with_component(BasicWallet)
    .build()?;
client.add_account(&wallet, false).await?;
```

### Minting (two transactions)

```rust
// 1. Faucet issues P2ID note.
let mint_request = TransactionRequestBuilder::new()
    .build_mint_fungible_asset(asset, wallet_id, NoteType::Public, rng)?;
let tx_id = client.submit_new_transaction(faucet_id, mint_request).await?;
await_commitment(&mut ctx, tx_id).await?;

// 2. Wallet consumes the note.
let consume_request = TransactionRequestBuilder::new()
    .build_consume_notes(vec![mint_note])?;
let tx_id = client.submit_new_transaction(wallet_id, consume_request).await?;
```

### Burning (two transactions)

```rust
// 1. Wallet creates and emits a BurnNote.
let burn_note = BurnNote::create(
    wallet_id, faucet_id, asset.into(), NoteAttachment::default(), rng,
)?;
let wallet_request = TransactionRequestBuilder::new()
    .own_output_notes(vec![burn_note.clone()])
    .build()?;
let tx_id = client.submit_new_transaction(wallet_id, wallet_request).await?;

// 2. Faucet consumes the burn note, destroying the supply.
let faucet_request = TransactionRequestBuilder::new()
    .build_consume_notes(vec![burn_note])?;
let tx_id = client.submit_new_transaction(faucet_id, faucet_request).await?;
```

Every transaction is proven locally before submission. The `submit_new_transaction`
call executes the transaction, generates the STARK proof, and submits the proof
alongside the public state delta.

## Notes

- **Testnet block times** mean transactions take a few seconds to commit. The
  demo polls `sync_state` every 500 ms and prints the confirming block number.
- **Midenscan URLs** use `/tx/<hex>` for transactions and `/account/<bech32>` for
  accounts.
