.PHONY: build-programs setup-workspace-tools deploy-stablecoin test-deploy-scripts clippy clippy-guest clippy-all check-benchmark test integration-test e2e test-apps check-lez-core-version fmt idl changelog release

# Builds every guest, or a subset: make build-programs PROGRAMS="amm token"
build-programs:
	./scripts/build-guests.sh $(PROGRAMS)

setup-workspace-tools:
	python3 scripts/setup-workspace-tools.py

deploy-stablecoin:
	./apps/stablecoin/tests/testnet/setup-stablecoin-testnet.sh

test-deploy-scripts:
	python3 -m unittest discover -s scripts/tests -p 'test_*.py'

clippy:
	RISC0_SKIP_BUILD=1 cargo clippy --workspace --all-targets -- -D warnings

# Every guest crate, all ported to the actor model.
GUEST_PROGRAMS := nft token twap_oracle token_mint_authority ata amm stablecoin integration_tests

clippy-guest:
	for program in $(GUEST_PROGRAMS); do \
		cargo clippy --manifest-path "programs/$$program/methods/guest/Cargo.toml" --all-targets \
			-- -D warnings || exit 1; \
	done

clippy-all: clippy clippy-guest

# The benchmark crate is excluded from the workspace, so workspace builds never compile it.
check-benchmark:
	RISC0_SKIP_BUILD=1 cargo clippy --manifest-path programs/benchmark/Cargo.toml --all-targets -- -D warnings

test: test-deploy-scripts
	RISC0_DEV_MODE=1 cargo test --workspace

integration-test:
	RISC0_DEV_MODE=1 cargo test -p integration_tests

# The spel e2e suites against a fresh local sequencer, after make build-programs.
# LEZ_DIR=<logos-execution-zone checkout> make e2e [SUITES="token nft-private"]
e2e:
	./e2e/run.sh $(SUITES)

# Wallet, AMM and token app tests (C++ and QML), with Qt from the flake's nixpkgs.
test-apps:
	./scripts/check-app-outputs.sh
	./scripts/test-apps.sh

# Every flake pins one lez_core rev, and each metadata.json declares that rev's version.
check-lez-core-version:
	./scripts/check-lez-core-version.sh

fmt:
	cargo +nightly fmt --all

# Program IDLs, generated from their core crates, which mark their message enum, state types
# and event trait. `make idl PROGRAM=<name>` generates only that one.
IDL_PROGRAMS := token nft twap_oracle token_mint_authority ata amm stablecoin

idl:
	@if [ -n "$(PROGRAM)" ] && ! echo " $(IDL_PROGRAMS) " | grep -q " $(PROGRAM) "; then \
		echo "$(PROGRAM) is not in IDL_PROGRAMS" >&2; exit 1; \
	fi
	@for program in $(IDL_PROGRAMS); do \
		[ -z "$(PROGRAM)" ] || [ "$$program" = "$(PROGRAM)" ] || continue; \
		cargo run -q -p idl-gen -- programs/$$program/core > "artifacts/$$program-idl.json.tmp" \
			|| exit 1; \
		mv "artifacts/$$program-idl.json.tmp" "artifacts/$$program-idl.json"; \
	done

changelog:
	git cliff -o CHANGELOG.md

# Cut a release: regenerate the changelog for VERSION, commit it, and tag that
# commit so the tag contains the changelog. Usage: make release VERSION=v0.3.0
# (omit VERSION to let git-cliff pick the next semver from the commit history).
release:
	@VERSION="$(VERSION)"; \
	if [ -z "$$VERSION" ]; then VERSION=$$(git cliff --bumped-version); fi; \
	echo "Releasing $$VERSION"; \
	git cliff --tag "$$VERSION" -o CHANGELOG.md && \
	git add CHANGELOG.md && \
	git commit -m "chore(release): $$VERSION" && \
	git tag -a "$$VERSION" -m "$$VERSION" && \
	echo "Tagged $$VERSION. Push with: git push origin $$(git rev-parse --abbrev-ref HEAD) $$VERSION"

# Build and run the Logos module test suites (amm, token, nft, stablecoin, oracle).
# Building each *-module-tests package runs its tests; -L prints their output.
.PHONY: test-modules
test-modules:
	nix build --no-link -L \
		.#amm-module-tests .#token-module-tests .#nft-module-tests \
		.#stablecoin-module-tests .#oracle-module-tests
