# Plans

## calc: units, currencies and crypto

calc converts and computes with units, then fiat currencies and crypto
currencies, whose rates are fetched in the background and cached so startup
never waits on the network. Decided 2026-11-13: rates from the European Central
Bank (fiat) and CoinGecko (crypto), fetched with the system's `curl` (no TLS
stack compiled into pikr).

| Phase                            | Status |
| -------------------------------- | ------ |
| 01 Units and conversions         | done   |
| 02 Fiat currencies (ECB)         | done   |
| 03 Crypto currencies (CoinGecko) | done   |

## CI and release

CI and release move onto the shared actions of kryptic-sh/actions, pinned by
commit with the release's tag in a comment.

| Phase                                     | Status      |
| ----------------------------------------- | ----------- |
| [04 CI and release](04-ci-and-release.md) | in progress |

## Refactor

The code against the organisation's rules on file size, seams, naming and Rust
idiom (asked 2026-12-23).

| Phase                                            | Status  |
| ------------------------------------------------ | ------- |
| [05 File seams, names and idiom](05-refactor.md) | planned |
