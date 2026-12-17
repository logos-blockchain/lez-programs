#!/usr/bin/env bash
# Builds what the e2e suites take from a LEZ or spel checkout, each with the toolchain its
# rust-toolchain.toml pins:
#
#   e2e/build-tools.sh lez <LEZ checkout>    # target/release/{sequencer_service,wallet}
#   e2e/build-tools.sh spel <spel checkout>  # target/release/spel
#
# CI caches the results under a key that includes this file's hash, so changing how they are
# built here rebuilds them.
set -euo pipefail

[ $# = 2 ] || { echo "usage: $0 lez|spel <checkout>" >&2; exit 1; }
cd "$2"
case "$1" in
  lez)
    cargo build --release --features standalone -p sequencer_service
    cargo build --release -p wallet
    ;;
  spel)
    cargo build --release --locked -p spel
    ;;
  *)
    echo "usage: $0 lez|spel <checkout>" >&2
    exit 1
    ;;
esac
