# Deployments

Live on-chain accounts per network.

## Testnet (LEZ v0.4.1)

| Network | Value |
|---|---|
| Sequencer | `https://testnet.lez.logos.co/` |
| LEZ | `v0.4.1` (actor model) |

Programs built from `1a549ea9` (`refactor/lez-v0.4.x`) with `make build-programs`, deployed
with spel `v0.8.1` following [`docs/testnet-runbook.md`](docs/testnet-runbook.md). A program's
id is the header account it was deployed to; every PDA below derives from it. All programs are
upgradable; the deployer's wallet holds the header keys.

### Programs

| Program | Program id (header account) | ImageID (hex) |
|---|---|---|
| token | `FWX7CEBW3fkYDYgrJUVvuhDgEP1XEk7QmnVkAjAbaK2Y` | `f55beffbaebed497c90ad487eab990d9d975987f37e215ec42418aa096536170` |
| amm | `G5nxpNTPv63KEjGG91FoE68g3oukpvAMp69AMhrbCYBK` | `f4b3736f4b9e24b710465ceaf87bb294ccbbe9917b4d342a91a8641f35190193` |
| twap_oracle | `8fLumb9URzazXdU4ytRzCcgzyZD9pecB36QgxwLyMqd9` | `5c495a1589d077d9d2d61da746e56b60724e86f47ec647addef38ad787d67748` |
| token_mint_authority | `5xNv1AqdHaU7JyFSazAajNmT11RRXAuY6Ea4MieZetDx` | `c0e717183a0490985fbd3b71a6689ef40ecd5367b38366aa54514604c31b805b` |
| stablecoin | `6nAHoNcC2DJhWKXe8zSx7uZHiM2XmavNN4jZPTE43d8X` | `8c9650e0e08df96c4470b12ed7d2e84cde20eac5b429a8316beab99811ec8243` |
| nft | `DCRRy1brERFcJyHeUXHi84MLrwBB2gxM53kuT9Wxmw6w` | `496a84f0569e8024f2547bb059842ae0dda02ce5da1ef1527dd9a0171058d35e` |
| ata | `CvZx4rWpfZ4hFsoUxsDNzH7ZN9R4xX8hgzdyegMoGMeQ` | `0506eb887d8a4c2bc137ab322e98b7f5c03f24a0582ea4de62b88fc099004465` |

### Program details

From `spel program-info <program id>` after each deploy. Each 96 KiB code segment is its
own account; `spel program-info --verify <binary>` checks a local build against them.

#### token

| Field | Value |
|---|---|
| Program id | `FWX7CEBW3fkYDYgrJUVvuhDgEP1XEk7QmnVkAjAbaK2Y` |
| ImageID | `f55beffbaebed497c90ad487eab990d9d975987f37e215ec42418aa096536170` |
| Code | 225,476 bytes in 3 segments |
| Segment 1 | `JCeHghkjzg1r6kPVysQQPJiDedGUufyiD9WySsHhMWCi` (98,304 bytes) |
| Segment 2 | `GaApAW1NFtHgVBWHskUhEny78shGhsmzbDy7msJtd1sk` (98,304 bytes) |
| Segment 3 | `BijgzJKTq6hEaoEpzXVqr2DkKCfvpjZEa9iNeXwHFUef` (28,868 bytes) |
| Upgrades | mutable (the deployer holds the header key) |

#### amm

| Field | Value |
|---|---|
| Program id | `G5nxpNTPv63KEjGG91FoE68g3oukpvAMp69AMhrbCYBK` |
| ImageID | `f4b3736f4b9e24b710465ceaf87bb294ccbbe9917b4d342a91a8641f35190193` |
| Code | 413,464 bytes in 5 segments |
| Segment 1 | `49USaBJXqmPdp95VX9hVabi1Fxx4S3LV7HUaVJYuRQgD` (98,304 bytes) |
| Segment 2 | `8PTZJBUdGDJGCVkZDa33AYiRJAXCfdDQWZugXRuLvnd7` (98,304 bytes) |
| Segment 3 | `DctcUpYshD41G1wSdUvHCZQGMBfPG4JFP7rfHJyeTdpf` (98,304 bytes) |
| Segment 4 | `36j4ZS6UpVrcyvZfF2D7SKqEPPMByueqXYrkjR1iZ73k` (98,304 bytes) |
| Segment 5 | `C2MnUnUxY8FWgURS1uKcn7gbtYRyzRQfotRhVCiWxZWS` (20,248 bytes) |
| Upgrades | mutable (the deployer holds the header key) |

#### twap_oracle

| Field | Value |
|---|---|
| Program id | `8fLumb9URzazXdU4ytRzCcgzyZD9pecB36QgxwLyMqd9` |
| ImageID | `5c495a1589d077d9d2d61da746e56b60724e86f47ec647addef38ad787d67748` |
| Code | 374,984 bytes in 4 segments |
| Segment 1 | `9SJ7thvU38Xgzf376EHM5411VUQuLBUPZGotsa7DkBY` (98,304 bytes) |
| Segment 2 | `Hy9az6P3pV225iZYJHRrSfs1QdBBy3cHYm7S599kbsAn` (98,304 bytes) |
| Segment 3 | `A9oWqgyShKBkUTgPSxVoRyRuULvPVo64RDQreqz5cxy1` (98,304 bytes) |
| Segment 4 | `5hVT4FGSYodx1x7kg6pKLHbdDueEWruB7zWiW2XNLptJ` (80,072 bytes) |
| Upgrades | mutable (the deployer holds the header key) |

#### token_mint_authority

| Field | Value |
|---|---|
| Program id | `5xNv1AqdHaU7JyFSazAajNmT11RRXAuY6Ea4MieZetDx` |
| ImageID | `c0e717183a0490985fbd3b71a6689ef40ecd5367b38366aa54514604c31b805b` |
| Code | 233,076 bytes in 3 segments |
| Segment 1 | `GrUCqg4dknwHMLUhQjDZXnhsee9qv13mQGmmNbZjciEb` (98,304 bytes) |
| Segment 2 | `FcsU7P4Z2fW7NchnfYKcMboBLcnfgYPyzwV6Tz3aiSeC` (98,304 bytes) |
| Segment 3 | `FUxDMJgvHroZhP2avTTRw5HC2kPaYkwcYt8mV9EUqTEQ` (36,468 bytes) |
| Upgrades | mutable (the deployer holds the header key) |

#### stablecoin

| Field | Value |
|---|---|
| Program id | `6nAHoNcC2DJhWKXe8zSx7uZHiM2XmavNN4jZPTE43d8X` |
| ImageID | `8c9650e0e08df96c4470b12ed7d2e84cde20eac5b429a8316beab99811ec8243` |
| Code | 455,408 bytes in 5 segments |
| Segment 1 | `2BgoXTyYCMcTRb4sdXJFma9HWLv9496cp4xCjfJdXmwa` (98,304 bytes) |
| Segment 2 | `8Jr8aTpSawUt9BUzRqQtrJvckNq4yrR9PtVPks81fTQa` (98,304 bytes) |
| Segment 3 | `DvcpVsLYbdghuwdyeHZ3dPXmvnHqkZwNh4iGgYcuQDLj` (98,304 bytes) |
| Segment 4 | `BL5DP318JzJ22q1YeE2zd57xxUCvb1aG6XpkET2SqShz` (98,304 bytes) |
| Segment 5 | `BeA4XxFMQKFPmiZNU1U68xY2eAM4yV1mzXXam7krEgf1` (62,192 bytes) |
| Upgrades | mutable (the deployer holds the header key) |

#### nft

| Field | Value |
|---|---|
| Program id | `DCRRy1brERFcJyHeUXHi84MLrwBB2gxM53kuT9Wxmw6w` |
| ImageID | `496a84f0569e8024f2547bb059842ae0dda02ce5da1ef1527dd9a0171058d35e` |
| Code | 220,036 bytes in 3 segments |
| Segment 1 | `GxDB6Dssjs6EndhEyq4XSyoNNESrzwmmpFas7Tt1EZa9` (98,304 bytes) |
| Segment 2 | `AFyL6dDhAmy8i6MzeE8iv1rmppgJfpDtkJfHgCH84VN3` (98,304 bytes) |
| Segment 3 | `5mCMcbGecQTZRWu7vRaqMBu5gCVssk8LAhjAMm43PXN6` (23,428 bytes) |
| Upgrades | mutable (the deployer holds the header key) |

#### ata

| Field | Value |
|---|---|
| Program id | `CvZx4rWpfZ4hFsoUxsDNzH7ZN9R4xX8hgzdyegMoGMeQ` |
| ImageID | `0506eb887d8a4c2bc137ab322e98b7f5c03f24a0582ea4de62b88fc099004465` |
| Code | 194,760 bytes in 2 segments |
| Segment 1 | `J9cJVyzG7Y5mPfhKZW4nGvVtxaKi1cxC1FXKGWQtV3vW` (98,304 bytes) |
| Segment 2 | `CQcLkxTbZzsrZM7q6rcHumY12FNQ3igLztGZinXSUKec` (96,456 bytes) |
| Upgrades | mutable (the deployer holds the header key) |

### Faucet mint authority

| Item | Account |
|---|---|
| Mint-authority PDA (token_mint_authority + token) | `Bm6y9B5wB1XR7wvEDWNTrqJDqyJexBQ2pmWsrekHzFPZ` |

Set as `mint_authority` on every token definition below, so anyone can claim more through the
faucet.

### Tokens

Created with `new-definition`; each definition minted its whole initial supply (1,000 tokens
at 18 decimals) to its first holding. Symbols are off-chain (the AMM registry); the token
program stores only the name.

| Symbol | Name | Definition | Initial holding | Initial supply |
|---|---|---|---|---|
| TKNA | Token A | `HmECYnR1VwgxM61FcoFPvx2JCF9MDx9jmYKapVx1VGb` | `DjhVGQa9ERVDKxHt7d1HciF9yRgtFnzbAPAzHWCcSWEh` | `1000000000000000000000` |
| TKNB | Token B | `88Zf33VCtg8PGFwgEbdWWtLUcPeb5K5tSz7voB5HmRs9` | `Bsu44dasxpJVgKKFzXTdbqmncYSWPSG8nSRgkBdLkuea` | `1000000000000000000000` |
| COLLATERAL | Collateral | `FRWmosWX4dgKNio1cK4LD1s2D6GU1qMfyMkFRMMtgvhg` | `HwtLBVZ5AZZ4EG2poVL6VjhtxEK7NvF7CEvTvbxjDR5d` | `1000000000000000000000` |

### AMM instance

Namespaced by `(owner, nonce)`: the default instance (all-zero nonce) of `amm-owner`.

| Item | Value |
|---|---|
| config PDA | `6JjeoMb4F6kcNZtNv5TjNaf5aBgYG889w2jpMWE7Bjxr` |
| owner (namespace) | `EQNMxp4VKTaBqGDsfZ2BNcW9L3YDunFAtDBREd9Js4og` |
| nonce | `0` (default instance) |
| authority | `EQNMxp4VKTaBqGDsfZ2BNcW9L3YDunFAtDBREd9Js4og` (the owner) |
| swap_fee_bps | `30` (0.30%) |
| protocol_fee_bps | `2000` (20% of the swap fee) |

### Pool — TKNA / TKNB

Created under the config above with 500 TKNA and 500 TKNB (opening price 1:1). The LP holding
got 500 LP minus the 1,000 base units (`MINIMUM_LIQUIDITY`) locked in `lp_lock_holding`.

| PDA | Account |
|---|---|
| pool | `3n5gKMY3Qmr6nQZDD7LxjSHSj9ETetTG57FUEagMkHA5` |
| vault_a (TKNA) | `AULEw3wsGNe39x8iB9NrDp5xBa7tBMGc61QuNY6yZEVZ` |
| vault_b (TKNB) | `Dg1avwBuMRESW43MkCfLfWnLhmbuHRtw7o6pQ8nChVmU` |
| pool_definition_lp | `GihYtTHB4XMjN5KNdrXua5VVz7nfu7XhT29tdvMeVKBw` |
| lp_lock_holding | `CyefmKWMKGU6YymuVaeFHwEnEoU2mu7burgUPas2hCwQ` |
| current_tick_account (twap_oracle) | `546ocvjNotGwh2Kc2Z25ur9g4mEk74xoCekLBz7a7qrX` |
| protocol_fee_a (TKNA) | `B1cKeRHsNSPJDvjRifwzy8YM91Ds4gE2VSzNNdzdGPAT` |
| protocol_fee_b (TKNB) | `CSq15Uo7inXydDza3B6VxhGjtzLoiSLp9frE6R7kxAZA` |
| LP holding (deployer) | `HNeBj1ivpCcFYc1tKBUXjBdesLq7UsxzLY6kyr7ozpqr` |

### TWAP oracle — pool as price source (48 h window)

Derived from the twap_oracle program id, the pool's current-tick account and
`window_duration = 172800000` (48 h). The oracle samples every `window / 2048` (84.4 s), and
`publish-price` needs a tick recorded within four intervals (5.6 min), which covers testnet's
slowest block gaps (up to 4 min). Shorter windows can't publish on testnet's 1–4 min blocks.
Nothing records ticks automatically: a fresh price needs `record-tick`, then `publish-price` in
a later block.

| PDA | Account |
|---|---|
| current_tick_account | `546ocvjNotGwh2Kc2Z25ur9g4mEk74xoCekLBz7a7qrX` |
| price_observations | `4kNLvpuduocSpRLZdzdgsSTRkPoMRmbkWJrXPFebzX8E` |
| oracle_price_account | `3y3nKEAmQ8vdSqWJ8Yyu9H7Q2vpEfYKLXu68vJtcV7A2` |

### Stablecoin

Initialized with COLLATERAL as its collateral and, following the spec's "Day 0" launch, with the
48 h price account of a stablecoin/COLLATERAL pool that didn't exist yet as its market price
oracle. A first position then borrowed stablecoin, seeded that pool (stablecoin as token A,
under the AMM config above) and opened its price accounts at the configured address; a
`RefreshGlobals { consult_oracle: true }` read the published price and ran the controller.

| Item | Account |
|---|---|
| engine | `HumR7fcrcb9K8g4GrvDxARkiFJhL8QtvSfJSFUhoe5N3` |
| stablecoin definition ("LEZ Stablecoin") | `RaqwkHHephukXegtvxMVW2Ne1HPHo4Q9sgqPFfFdoZa` |
| surplus holding | `AeBJ27gPecxy8ExYuLzZsHsUnJVArtBWUX2C4rwZigK3` |
| admin and freeze authority | `GZ7SxBbr8ebXndMsa2pCPAsRaZKRyjmMsHhLxCf89wT3` |
| collateral definition (COLLATERAL) | `FRWmosWX4dgKNio1cK4LD1s2D6GU1qMfyMkFRMMtgvhg` |
| market price oracle (twap_oracle price account) | `C1Kfi6xAfVb9wviMTkpkttqMWgVk3rRzXPPNSdS3rGzg` |
| its pool (stablecoin / COLLATERAL) | `9c5davrwEsp9BU3dq64RcsUKXcyZz1F68rvU6Xw48fJH` |
| its current_tick_account | `BbuBJUm1MDMiHYZNy1CXMtpT7Rt83YHCwPqBCB3o2i7M` |
| its price_observations (48 h) | `5tEsyorGrxhz9eSPXuwFzz4TgtrZavLmK6V7FYhQVdCQ` |

| Parameter | Value |
|---|---|
| stability fee | `1000000000001500000000000000` per ms (~5% / year) |
| minimum collateralization ratio | `1500000000000000000000000000` (150%) |
| redemption price | `1000000000000000000000000000` (1.0 COLLATERAL per stablecoin) |
| controller gains | proportional `1000000000`, integral `0` |
| minimum ms between rate updates | `60000` |
| maximum oracle price age | `86400000` ms (24 h) |
| minimum debt | `10000000000000000000` (10 stablecoin) |
| debt ceiling | `1000000000000000000000000` (1,000,000 stablecoin) |

### Stablecoin market

The first position and the stablecoin/COLLATERAL pool its oracle reads.

| Item | Account |
|---|---|
| position owner (also its collateral holding) | `HwtLBVZ5AZZ4EG2poVL6VjhtxEK7NvF7CEvTvbxjDR5d` |
| position vault | `EaUUJ9rBh9oW2xmuudiiTXs23tK33i811Qq34QKWdqU7` |
| stablecoin holding (borrowed into) | `8ENGFuUS8xegM466FSZaRi2xfDhAtPz9aKLAyqytphv4` |
| pool | `9c5davrwEsp9BU3dq64RcsUKXcyZz1F68rvU6Xw48fJH` |
| vault_a (stablecoin) | `4o9fa14HHC7gxXdTZ8fCoSWvrPaFqK5kYadmu8EH9nKU` |
| vault_b (COLLATERAL) | `C8aEHkuxVmPobh2fMD8MXQfSND2MdLU2vVUT4uW5y2s2` |
| pool_definition_lp | `53XTcdMxm5QGBRpyTBocxrYMsGh87kvf321yKFfKrS8x` |
| lp_lock_holding | `811zzQbMUvzYnUvxrx2gm4HQsBkcH4L56Fj3QLs438KH` |
| protocol_fee_a (stablecoin) | `5vXfSJ12SZT5EGMzTQu84VTxzFGRiu1vMD3Y9CPpff4V` |
| protocol_fee_b (COLLATERAL) | `HoizChjbVXvZ9TwTgDbKAiTweFzoVwJMnizzbvDikgxY` |
| LP holding (deployer) | `6mat6xBf7YJ4daTPQNWNGhQLkZpUNhrH7fjhS7isHcZ9` |

The position deposited 600 COLLATERAL and borrowed 200 stablecoin (300% collateralized); the
pool was seeded with 100 stablecoin and 100 COLLATERAL (1:1, the redemption price).

### Deployment cost

Fees in native units, paid by one fee payer and measured as the change in its balance. A
deploy is one transaction per 96 KiB code segment plus the header's.

| Step | Transactions | Fee |
|---|---|---|
| token deploy, aborted (the wallet stopped waiting for segment 2; redeployed fresh) | 1 | 236,744 |
| token deploy (3 segments) | 4 | 4,677,754 |
| amm deploy (5 segments) | 6 | 9,173,392 |
| twap_oracle deploy (4 segments) | 5 | 8,538,498 |
| token_mint_authority deploy (3 segments) | 4 | 4,831,280 |
| stablecoin deploy (5 segments) | 6 | 10,180,048 |
| nft deploy (3 segments) | 4 | 4,518,320 |
| ata deploy (2 segments) | 3 | 3,905,296 |
| Token A `new-definition` | 1 | 276,184 |
| Token B `new-definition` | 1 | 276,184 |
| AMM `initialize` | 1 | 335,768 |
| Pool `new-definition` (500 / 500) | 1 | 4,060,800 |
| `swap-exact-input` (1 TKNA → TKNB) | 1 | 1,624,392 |
| `swap-exact-output` (TKNB → 0.5 TKNA) | 1 | 1,632,648 |
| `create-price-accounts` (48 h window) | 1 | 2,898,640 |
| `record-tick`, no-op (within one sampling interval of the first observation) | 1 | 2,759,328 |
| `publish-price`, no-op (fewer than two observations) | 1 | 2,761,472 |
| `record-tick` | 1 | 4,440,792 |
| `publish-price` | 1 | 2,985,560 |
| Faucet `faucet-mint` (10,000 TKNA into a fresh holding) | 1 | 1,856,856 |
| COLLATERAL `new-definition` | 1 | 278,032 |
| Stablecoin `initialize` | 1 | 1,430,296 |
| Stablecoin `accrue-stability-fee` | 1 | 776,680 |
| Stablecoin `open-position` (600 COLLATERAL) | 1 | 1,319,376 |
| Token `initialize-holding` (stablecoin holding) | 1 | 339,720 |
| Stablecoin `generate-debt` (200 stablecoin) | 1 | 1,647,400 |
| Stablecoin pool `new-definition` (100 / 100) | 1 | 4,062,208 |
| Stablecoin pool `create-price-accounts` (48 h window) | 1 | 2,894,720 |
| Stablecoin pool `record-tick` | 1 | 4,440,792 |
| Stablecoin pool `publish-price` | 1 | 2,981,600 |
| Stablecoin `refresh-globals` (consulting the oracle) | 1 | 1,845,440 |
| **Total** | **56** | **93,986,220** |

## Testnet legacy (v0.2.4)

| Network | Value |
|---|---|
| Sequencer | `https://testnet-legacy.lez.logos.co/` |
| Explorer | `https://explorer.testnet-legacy.lez.logos.co/` |

Programs built from tag `v2.0.1` with `cargo risczero build` (release profile).

### Programs

| Program | ImageID (hex) | ImageID (base58) |
|---|---|---|
| token | `14b3bc6cc129d0359f9595ba0f60a13e4a8df08ffe8eb1a83251c47abecc67a8` | `2Pp7aXgGY9Lsox326tcY58KAD6VmzYB8wquZw83nhUyV` |
| amm | `cf93244a56a4bb974b72a5f5fa2fe68906709dd17ce422367baef195b57c1709` | `EyHXXf4r1CfqSfLUUyDeL7Tqod89pKRydMhovhAedGkY` |
| twap_oracle | `5681e27c27b3ece4a7c161bbf8e12e6ece6ca69925a87b77f9e193fa4a249b31` | `6pgw6c78ZkWjz3Hjmnro4yGLZTSFsw6kNpJEwKgz2SAC` |
| token_mint_authority | `1ea6d932d240e54e53682547e6d9f08a03a42bd9bbaa8e6b4a9974fc86d1e70e` | `34eny5SUVoZX5FkQ9YgGsthnccH6CtDDvFc2ymuo4gyB` |

### Faucet mint authority

| Item | Account |
|---|---|
| Mint-authority PDA (base58) | `GmAwyCjGaT7ocZ2ePDgGFmNw9Yv51ohG421dHMukZRQC` |
| Mint-authority PDA (hex) | `ea301b814c93699a5f788c3394082f3c28490ed95e4f3559aa3bbcf0b6ae50d1` |

Set as `mint_authority` on every faucet token definition (Token A and Token B below).

### Token accounts

| Label | Role | Account |
|---|---|---|
| token-a-def | Token A definition | `642odmr8h1SYNkkeFeESuJ3wRWNUmJYY1Yi6KSdFs51s` |
| token-b-def | Token B definition | `5AyxKGHttD31qazmaRDqBM1eF2Yd8NzobZKw3dvdkguj` |

### AMM instance

| Item | Value |
|---|---|
| config PDA | `3oDQXpmuyfELVo37HRdGY5QQCtpwrWxTPbQVkB9m3W8t` |
| owner (namespace) | `58z1Msc9GPvGpdeKnTiz9dnKAKhXSc6cnpBuSNJPQh4L` |
| nonce | `0` (default instance) |
| authority | `Ex8DT7BhKcNzLGm5a6VjNa7HtxCCcfYMdPFUzTEKHmkb` |
| swap_fee_bps | `30` (0.30%) |
| protocol_fee_bps | `0` |

### Pool — TKA / TKB

Derived from the amm ProgramId + config + `(token-a-def, token-b-def)`.

| PDA | Account |
|---|---|
| pool | `5HpRvWvLuGAT3jkYeDVv8fqpgThS7zgB8uHbgTX4Q92k` |
| vault_a | `7ASWbHzgK1m1ADvELrRQZz7egYzJY2t2ppRVAMmzkSWH` |
| vault_b | `FgvDQE2M7Jey9myidy19Yzfi62hk74ia1wZYuh3N9Krq` |
| pool_definition_lp | `Nk35PPioaesBWP74r6PZAz5C26SNcdEac6Xp5rTm6BR` |
| lp_lock_holding | `EtYUS1Ee2cMvfEYChf9fv45RWYrgLSmo8yRFu2ajooda` |
| current_tick_account | `8JXTD35tGndyHe4cgUvSQJ8rHvSk1eE2eJMfSwHeURnk` |
| protocol_fee_a | `GZsW3MUo2nPJK3VnWMpebaFkVNKMv2EMBVY6JWJk5azR` |
| protocol_fee_b | `GdDZpfiU571smwJ37qYk8swyMqz1VvgmQVBMCwHRNs4Y` |

### TWAP oracle — pool as price source (24h window)

Derived from the twap ProgramId + `pool` + `window_duration = 86400000`.

| PDA | Account |
|---|---|
| current_tick_account | `8JXTD35tGndyHe4cgUvSQJ8rHvSk1eE2eJMfSwHeURnk` |
| price_observations | `BQwDNhqKEusjix2tMaghJDzdRMeoNoCFb2vbQF2ndXDz` |
| oracle_price_account | `BhYDumn3h28h2LPJBcEVCJLemPCaDzVKWZjTNTP5RuFb` |
