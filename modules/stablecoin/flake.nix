{
  description = "Logos Stablecoin core module — actor-state reads and public transactions for LEZ 0.4";

  inputs = {
    logos-module-builder.url = "github:logos-co/logos-module-builder/0.3.3";
    # Same lez_core rev as the repo-root flake (0.8.1 plus PR #90); see there for the rationale.
    lez_core.url = "github:logos-blockchain/logos-execution-zone-module?rev=c4a403de2e8a9eb5b02e51890090b636740956d3";

    # The repo-root flake supplies the stablecoin_ffi crate. stablecoin_ffi is a Cargo
    # workspace member (it path-depends on stablecoin_core / token_core under programs/*), so it can only be built with the whole
    # workspace as source — which the root flake does via `self`. Reference the
    # root flake here and pull stablecoin_ffi from it, so this module builds standalone
    # (module_path=modules/stablecoin) under the release CI's `nix build .#lgx-portable`.
    lez_programs.url = "path:../..";
  };

  outputs = inputs@{ logos-module-builder, lez_programs, ... }:
    logos-module-builder.lib.mkLogosModule {
      src = ./.;
      configFile = ./metadata.json;
      flakeInputs = inputs;
      externalLibInputs = {
        stablecoin_ffi = { input = lez_programs; packages.default = "stablecoin_ffi"; };
      };
    };
}
