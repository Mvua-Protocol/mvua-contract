<p align="center">
  <img src="./assets/banner.svg" alt="Mvua Protocol contracts: parametric climate insurance on Stellar, in Soroban" width="100%">
</p>

<h1 align="center">Mvua Protocol Contracts</h1>

<p align="center">
  <a href="./.github/workflows/ci.yml"><img src="https://github.com/Mvua-Protocol/mvua-contract/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/Stellar-testnet-14324e.svg" alt="Network: testnet">
  <img src="https://img.shields.io/badge/soroban--sdk-23.0.0-c96a43.svg" alt="soroban-sdk 23.0.0">
</p>

<p align="center">
  <b>Parametric climate insurance for the people who feed us, built on <a href="https://stellar.org">Stellar</a> with <a href="https://soroban.stellar.org">Soroban</a>.</b>
</p>

<p align="center">
  <a href="https://mvua-site.vercel.app"><b>mvua-site.vercel.app</b></a>
</p>

Mvua lets smallholder farmers and climate exposed communities buy micro insurance policies in USDC, and pays out automatically when on chain weather data crosses a predefined index trigger. No claims adjusters, no paperwork: a failed season becomes a payout in minutes, not months.

> Status: **pre alpha**, in active development. Contracts are not deployed to mainnet. Everything currently targets Stellar testnet.

<!-- PLACEHOLDER_BODY -->

## This repository in the whole project

Mvua Protocol is built as separate repositories under the [Mvua-Protocol](https://github.com/Mvua-Protocol) organization. **This repository is the on chain core**: the Soroban smart contracts that hold funds, verify weather data, decide payouts, and move money. Everything financial happens here.

| Layer | Repository | What it does |
|---|---|---|
| Interface | [`mvua-app`](https://github.com/Mvua-Protocol/mvua-app) | Web app: pool dashboards, policy purchase, payout explorer. |
| **On chain core** | **`mvua-contract`** (this repo) | **Risk pools, policies, oracle adapter, trigger engine, payout vault.** |

The banner above shows the picture: the web app is the window, and these contracts are the machine behind it. The app never holds funds or decides outcomes; it only reads state and submits signed transactions. The contracts are the source of truth.

## Why parametric insurance

Traditional insurance needs loss assessors, forms, and disputes, which makes small policies uneconomical. Parametric insurance pays on an objective, measurable index instead: cumulative rainfall, consecutive dry days, or vegetation health. The index is the contract. Farmers get paid when the data says the season failed, and anyone can verify every payout on chain.

## Architecture

```
                      ┌─────────────────────────┐
                      │   Weather data sources   │
                      │  Open-Meteo / NOAA /     │
                      │  satellite (NDVI)        │
                      └───────────┬─────────────┘
                                  │ signed observations (ed25519)
                                  ▼
┌──────────┐  premium   ┌──────────────────┐  median  ┌──────────────────┐
│  Farmer  │──────────►│     Risk Pool     │◄─────────│  Oracle Adapter   │
│ (USDC)   │           │  junior/senior    └──────────┤ publisher registry│
└────┬─────┘           │  tranches, fees     │        └────────┬─────────┘
     │ policy NFT      └─────────┬──────────┘                  │ index series
     ▼                           │ reserves                    ▼
┌──────────┐            ┌───────▼─────────┐          ┌──────────────────┐
│  Policy  │            │   Payout Vault   │◄─────────│  Trigger Engine   │
│ (NFT)    │            │ claimable balance│  payout  │ index definitions │
└──────────┘            │     batches      │  list    │ severity curves   │
                        └──────────────────┘          └──────────────────┘
```

- **Risk pool**: holds premiums and tranche capital in USDC. The junior tranche takes first loss; the senior tranche is protected. Solvency is an enforced invariant, not a promise.
- **Policy**: each policy is a non fungible certificate carrying coverage amount, region, window, and severity curve.
- **Oracle adapter**: independent publishers sign weather observations; the contract verifies ed25519 signatures and aggregates a median. Stale data blocks triggers rather than firing them.
- **Trigger engine**: deterministic index formulas (rainfall shortfall, consecutive dry days, NDVI drop) evaluated against the oracle series.
- **Payout vault**: resumable batch payouts into Stellar claimable balances, so farmers never need XLM for fees.

## Crates

The workspace is a set of focused Soroban contract crates plus shared support crates.

| Crate | Role | Status |
|---|---|---|
| `common` | Shared error codes, value types, basis point math, and storage TTL helpers | shared, in use |
| `risk-pool` | Pool creation, tranches, premiums, season lifecycle, settlement | **implemented** (see below) |
| `policy` | Policy certificates and lifecycle | **implemented** (see below) |
| `oracle-adapter` | Publisher registry, ed25519 signed observations, median aggregation | **implemented** (see below) |
| `trigger-engine` | Index definitions and deterministic evaluation | **implemented** (see below) |
| `payout-vault` | Resumable batch payouts to claimable balances, pause | **implemented** (see below) |
| `test-utils` | Shared test fixtures, scenario builders, mock publishers | shared, in use |
| `integration-tests` | End to end tests wiring all five contracts through one full season | tests only, in use |
| `backtest` | Replays historical seasons from `data/history` through the real trigger-engine and reports triggers and payouts | host only tool, in use |

"scaffolded" means the crate compiles with its storage layout (`DataKey`) and error model (`#[contracterror]`) in place and a constructor, with business logic landing in later sprints. See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) for the authoritative storage and error tables.

### risk-pool: what is implemented

The risk pool is the furthest along. It currently supports the full capital and season lifecycle:

- **Pools and tranches**: `create_pool`, `deposit`, and `withdraw` across a junior (first loss) and senior tranche, tracked with per holder receipts that behave like internal share balances.
- **Season lifecycle**: `open_season`, `activate_season`, `close_season`, and `settle_season` move a season through Open, Active, Closed, and Settled states with guarded transitions.
- **Premium intake**: `collect_premium` accepts USDC premiums into an active season, splitting a capped protocol fee into a separate treasury from the reserves that back payouts.
- **Settlement waterfall**: `settle_season` applies an asymmetric waterfall. Surplus flows entirely to the junior tranche; losses are absorbed junior first, then senior, with any residual beyond both left unabsorbed. Profit and loss reallocate tranche capital, which changes receipt share price, rather than touching reserves directly.
- **Reads**: `pool_config`, `tranche`, `receipt`, `solvency`, `season`, and `treasury` expose state for the app and indexer.

Full rationale for the settlement model is recorded in the design decision log (private planning repo, DR-0021).

### policy: what is implemented

The policy contract is the buyer facing certificate and its lifecycle. It holds no value itself: premiums flow into the risk pool and refunds flow back out of it.

- **Quote and mint**: `quote` prices coverage against the pool's provisional linear curve, and `mint` re-quotes, checks the price against the buyer's `max_premium`, collects the premium into the risk pool, and mints an `Active` certificate recording the gross paid and the net reserved.
- **Lifecycle**: a forward state machine, `Active` to `Triggered` to `Paid` for a claim, `Active` to `Expired` after the coverage window, and `Active` to `Cancelled` before it opens. `mark_triggered` and `mark_paid` are guardian only; `expire` is permissionless once the window has ended.
- **Cancellation**: an owner may `cancel` before the coverage window opens, which refunds the reserved net premium from the risk pool (fees already accrued to the treasury are not reversed).
- **Off chain metadata**: each policy carries an opaque `BytesN<32>` pointer (`set_metadata`, `metadata`) that resolves off chain, so no personally identifying information is ever stored on chain.
- **Batch purchase**: a cooperative funds a bounded list of policies in one atomic `mint_batch` call, each policy owned by its own farmer; the batch is capped so it stays within instruction limits, and a larger group is split into several calls.
- **Transferability**: transfers are off by default per pool. A guardian may enable them with `set_transferable`, after which the owner of an `Active` policy may `transfer` it; a triggered, paid, or expired policy cannot change hands.

The premium curve is a documented placeholder pending calibration against the index model (private planning repo, DR-0022).

### oracle-adapter: what is implemented

The oracle adapter is the protocol's trust boundary for external weather data. The trigger engine will consume only the trusted median it produces, never a raw observation.

- **Publisher registry**: `propose_publisher`, `execute_publisher`, and `cancel_publisher` add or remove a publisher's ed25519 key behind a timelock, so guardians have a cancellation window against a compromised key. A removal deactivates the key rather than deleting it, so past observations keep a resolvable author.
- **Signed ingestion**: `submit` authenticates an observation by verifying an ed25519 signature over the observation payload, not by a Stellar account signature, so a weather station never needs an on chain account. A negative value or a future timestamp is rejected, and a forged signature fails verification. Each publisher's timestamps must strictly increase per region and metric, so a signed observation is accepted at most once and cannot be replayed.
- **Trusted median**: `median` takes one value per active publisher, its latest accepted, unchallenged, and fresh observation, and returns their median only when at least two distinct publishers are represented and the data is within the staleness bound (default 48 hours). Otherwise it reports the index as stale, so a payout can only fire on data that is both fresh and corroborated, and no publisher gains weight by submitting more often.
- **Challenge**: guardians may `challenge` and `unchallenge` a publisher's latest observation to exclude it from the median.
- **Reads**: `is_publisher`, `publisher_info`, `pending_publisher`, `observation`, `reporters`, `is_challenged`, and `staleness_bound` expose state for the app and indexer.

The reporter cap, minimum publisher count, staleness bound, and registry timelock are provisional and governance tunable, pending calibration on testnet (private planning repo, DR-0024).

### trigger-engine: what is implemented

The trigger engine turns a season's daily index values into an irreversible payout severity. It holds immutable index definitions and drives each coverage window through a fail safe state machine.

- **Index definitions**: `create_index` stores an immutable `IndexDefinition` (rainfall shortfall or consecutive dry days) with a monotonic id and no update path, so policies keep the terms they were sold under; a new definition gets a new id. Parameters are validated per kind, and a definition that could never evaluate deterministically is rejected.
- **Daily ingestion**: `record_day` folds each day's median into a bounded per window accumulator (cumulative rainfall, and the longest consecutive dry run) in one pass, so the contract never stores an unbounded daily series. Days must arrive strictly increasing; a replay, an out of order day, a negative value, or a day past the window length is rejected.
- **Integrated oracle feed**: `record_day_from_oracle` records a day by reading the trusted median from `oracle-adapter` on chain for the index's own region and metric, so the value is corroborated rather than asserted. A stale or under sourced oracle traps the cross call and no day is folded. The guardian `record_day` feed is retained as a fallback and shares the same reduction; the oracle address is set with `set_oracle`.
- **Deterministic evaluation**: `evaluate` is permissionless and pure. An incomplete window is reported stale so a payout can never fire on partial data. On a breach it moves the window from healthy to triggered, computing the shortfall or dry run severity in basis points exactly as the index spec's golden vectors require.
- **Finalization and payout**: `finalize` is guardian only and permitted only after a challenge window has elapsed since the trigger, then writes an irreversible finalized state with its severity. `payout_for` scales a coverage amount by that severity, rounding down to favor the pool.
- **Reads**: `index_def`, `trigger_state`, `accumulator`, `index_count`, and `oracle` expose state for the app and indexer.

The challenge window and the index parameters are provisional and governance tunable. The direct `oracle-adapter` median cross call is now wired (`record_day_from_oracle`); the integrated testnet flow that runs a full season end to end through it is deferred to the integrated flow sprint (private planning repo, DR-0025 then DR-0027).

### payout-vault: what is implemented

The payout vault turns a finalized trigger into money a farmer can collect. Soroban cannot mint a classic Stellar claimable balance, so the vault keeps its own per holder claim ledger and pushes funds on demand, which needs no XLM or signature from the recipient.

- **Guarded funds movement**: money leaves the pool only through the new `risk-pool.pay_out`, which the pool authorizes to the single vault address registered by `set_payout_vault`. It decrements reserves under the solvency invariant and records the amount against the season's `payouts_paid`, so settlement still reconciles.
- **Resumable batch payouts**: `pay_batch` pays a bounded batch (up to 20) of guardian asserted entries. Each entry is confirmed on chain by `trigger-engine.payout_for`, which traps unless the window is finalized, so no payout fires without finalization. A large region is chunked client side against a per window checkpoint; a policy that already has a payout record is skipped, so an overlapping retry never double pays. `close_batch` seals a window.
- **Claims**: `claim` pushes a holder's accrued balance to their address and zeroes the ledger before the transfer. It is permissionless and never blocked by the pause flag, so a recorded payout can always be collected.
- **Emergency pause**: `pause` and `unpause` are guardian only and block new payouts without ever blocking claims (FR-PAY-5).
- **Reads**: `admin`, `is_paused`, `claimable`, `payout`, and `batch` expose state for the app and indexer.

The guardian asserted entry model (the vault trusts the guardian for a policy's owner and coverage while still gating the payout on the on chain finalization) and the direct on chain policy record read are provisional; see the private planning repo, DR-0026.

<!-- PLACEHOLDER_TAIL -->

## Design documents

The contract design is written down before it is built. These live in [`docs/`](docs/):

- [Architecture](docs/ARCHITECTURE.md): module map, storage layout, error model, authorization, and the upgrade pattern.
- [Threat model](docs/THREAT-MODEL.md): assets, trust boundaries, adversaries, and mitigations.
- [Index definitions](docs/INDEX-SPEC.md): the trigger formulas, severity curve, and golden test vectors.
- [Upgrade and governance](docs/UPGRADE-GOVERNANCE.md): guardian multisig, timelock, and migration procedures.

## Getting started

Prerequisites:

- Rust, pinned in [`rust-toolchain.toml`](./rust-toolchain.toml) (rustup installs the exact channel automatically).
- [Stellar CLI](https://developers.stellar.org/docs/tools/developer-tools/stellar-cli) for building and deploying Wasm.

```bash
git clone https://github.com/Mvua-Protocol/mvua-contract
cd mvua-contract

cargo fmt --all --check                                   # formatting gate
cargo clippy --workspace --all-targets -- -D warnings     # lint gate (warnings deny)
cargo build --workspace                                   # build all crates
cargo test --workspace                                    # run the test suite
```

The toolchain, the `soroban-sdk` version, and every other dependency are pinned exactly. Lockfiles are committed. A version bump requires a documented decision first, so a fresh clone builds the same bytes.

## Testing

| Command | What it runs |
|---|---|
| `cargo test --workspace` | Unit and integration tests for all crates |
| `cargo test -p integration-tests` | End to end test: all five contracts wired through one full season |
| `cargo run --release -p backtest -- --data data/history/NG_KAN.csv --start 06-01 --days 122` | Backtest a rainfall index over 34 historical seasons |
| `cargo clippy --workspace --all-targets -- -D warnings` | Lint gate (warnings deny) |
| `cargo fmt --all --check` | Format gate |
| `cargo test --workspace -- --include-ignored testnet` | Testnet integration suite (later in Phase 1) |

Contracts are tested with the Soroban test host, including property style tests over the settlement waterfall so surplus and loss cases stay balanced across the full range of inputs. The `integration-tests` crate registers all five contracts on one test host, wires them as a deployment would, and drives a full rainfall season from capital and premium intake through signed observations, the on chain oracle median feed, evaluation, finalization after the challenge window, batch payout, and claim, advancing ledger time to clear the publisher timelock and challenge window that a testnet run would wait out in wall clock time.

## Deployment (testnet)

The deploy and season scaffold lives in [`scripts/testnet`](./scripts/testnet).
`deploy.sh` builds, deploys, and wires all five contracts; `season.sh` drives one
rainfall season as staged steps that wait out the seven day publisher timelock and
the twenty four hour challenge window. Start with:

```bash
MVUA_TOKEN=<token-contract-id> SOURCE=<deployer-account> ./scripts/testnet/deploy.sh
```

then run the season stages in order (see the scaffold's README). The underlying
CLI pattern each script uses is:

```bash
stellar contract deploy \
  --wasm ./target/wasm32v1-none/release/risk_pool.wasm \
  --network testnet \
  --source <deployer-account>
```

The contracts are live on Stellar testnet. Open any id on
[Stellar Expert](https://stellar.expert/explorer/testnet) to read its state:

| Contract | ID |
|---|---|
| `risk-pool` | [`CB5S3UUG...2C6GP`](https://stellar.expert/explorer/testnet/contract/CB5S3UUGWB6FWWKKX45YBGOWCW3UXDIG6ECOT44ML65X7ALNG3L2C6GP) |
| `policy` | [`CAY4U7XF...4GUZJ`](https://stellar.expert/explorer/testnet/contract/CAY4U7XFKMULFTMJP3YS66VNCVFDVGJMM5JGEBPFCVPZYXABBUZ4GUZJ) |
| `oracle-adapter` | [`CA3MHGDN...EMIZI`](https://stellar.expert/explorer/testnet/contract/CA3MHGDNFBWDFX4EVMJN2ZSN2S5MIGPQNITAYDL6UW7AORUNLINEMIZI) |
| `trigger-engine` | [`CBILV7F6...AZRR`](https://stellar.expert/explorer/testnet/contract/CBILV7F6PKECVKSYR23RU5VWYGRWKDTFF6EUY53RM6DF6SNYF2MGAZRR) |
| `payout-vault` | [`CB2FGWXE...CA5PH`](https://stellar.expert/explorer/testnet/contract/CB2FGWXE4MD54GOSUDQ3FIAZAYU3ZVD345BWFVFITLBH3BCPPFFCA5PH) |
| settlement token | [`CAOXWNHS...MGBL`](https://stellar.expert/explorer/testnet/contract/CAOXWNHSM7RCF6Z7OQXVOOPE2BBJMCLKZNKRDY23KU6THZLCR7LKMGBL) |

A full season settled end to end on the first deployment: the drought index triggered, the
trigger finalized after the challenge window and the payout was released and claimed,
matching golden vector G3 (severity 2857 bps, payout 2857000). On chain proof:
[finalize](https://stellar.expert/explorer/testnet/tx/81d77cc957f6b54741b9a713bb4e3f232edb5ccb2da7bfba3d824b60b9678d1c),
[payout](https://stellar.expert/explorer/testnet/tx/f3dc31b40ecea54034489099959d59a6b859d158f1f2c081a3cf2a5da18bd087),
[claim](https://stellar.expert/explorer/testnet/tx/54dbde6b4f543cb3db7b0d1544b9ee09f857d3d27fa6223fa4f4ea4fbef44e3e).
`oracle-adapter` was redeployed on 2026-11-09 with the replay fix (DR-0035), so the first season ran on the previous oracle (`CD4XMGP7...2PLWI`). It was redeployed again on 2026-12-24 so that rain reports no longer pay the contract's rent (DR-0046), and has received the daily reports since 2027-01-01; the proving season and the 30 day live run used [`CCB4A2D3...TWSWF`](https://stellar.expert/explorer/testnet/contract/CCB4A2D3HYHRRL5XWEPRQPVPC4FD2GAU63WLQOXCW6AFLPNA64ETWSWF). `risk-pool`, `policy` and `payout-vault` were redeployed on 2026-11-23 (per season fee caps and `withdraw_fees`, DR-0043; an expired policy can still be paid, DR-0044; the vault checks each payout against the policy record, DR-0045; soroban-sdk 23.5.3). The first season's contracts were `CBCM4INQ...N6KBB`, `CBVAHVPC...LJVFM` and `CAVTQ46Q...EVK5A`. A proving season on the new contracts (2026-11-23 to 11-29) exercised each change: [expire](https://stellar.expert/explorer/testnet/tx/f664228245c0547cb19808e0347cb3efc3564d79aa89000027b6eb4f5b4a1e6e), [finalize](https://stellar.expert/explorer/testnet/tx/db026b73257237397addfb9a6dc48bf4d45999ccefd53b889064fa99c69e6fb5), [payout](https://stellar.expert/explorer/testnet/tx/2bc9b5cc1998dc7275e0178f2c1383ca981b11d6f398e39e16bb0598898aabd4), [triggered from expired](https://stellar.expert/explorer/testnet/tx/46b7f65c1f6470c310befd4d519aa8e62b93ead935d4b8cc2b766cec6bd74f4b), [claim](https://stellar.expert/explorer/testnet/tx/efeb0ed9c1981eb0898000ae8d99eae275a4896effe2b4222d9d3a5637001300), fee payouts to [publishers](https://stellar.expert/explorer/testnet/tx/d008a3ec3ce64fc4af7529d957bb42ee67a84341d9a55fb98f2f425b28f7f842) and the [protocol](https://stellar.expert/explorer/testnet/tx/93266d1afae3da2587dc781e9782c3c0b99975d358706ec9e5194a5d7142678a); reserves reconciled to the unit. Testnet only, pre alpha, not audited; addresses may change on a redeploy.

## Roadmap

| Milestone | Status |
|---|---|
| Governance, CI, pinned toolchain, design docs | done |
| Risk pool: capital, seasons, premiums, settlement | done |
| Policy, oracle adapter, trigger engine, payout vault | in progress |
| Full lifecycle wired end to end in the test host | done (`integration-tests`) |
| Full lifecycle wired end to end on live testnet | planned |
| Publisher service and index backtests | planned |
| Audit preparation and beta season | planned |
| Mainnet v1.0.0 | planned |

## Security

This is financial infrastructure, and we treat it that way. Please read [`SECURITY.md`](./SECURITY.md) before disclosing anything: report privately, and never open public issues for vulnerabilities. Production code paths avoid panics; solvency is an enforced invariant; and an external audit is planned before any mainnet deployment.

## Contributing

Contributions are welcome. Read [`CONTRIBUTING.md`](./CONTRIBUTING.md) for the workflow, conventions, and what makes a pull request mergeable. In short: conventional commit titles, exact dependency pins, formatting and clippy gates green, and no em dashes anywhere. Good first issues are labeled `good first issue`.

## License

[MIT](./LICENSE) (c) the Mvua Protocol contributors.
