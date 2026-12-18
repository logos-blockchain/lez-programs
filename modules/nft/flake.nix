{
  description = "Logos NFT core module — NFT Program reads, planning, and submission";

  inputs = {
    logos-module-builder.url = "github:logos-co/logos-module-builder/0.3.3";

    # Core wallet module dependency. The input name must match the
    # metadata.json `dependencies` entry so the builder resolves it as a module
    # dependency. lez_core 0.8.1 plus PR #90, whose wallet-ffi is LEZ v0.4.1, the LEZ the
    # programs build against.
    lez_core.url = "github:logos-blockchain/logos-execution-zone-module?rev=c4a403de2e8a9eb5b02e51890090b636740956d3";

    # The repo-root flake supplies the nft_ffi crate. nft_ffi is a Cargo
    # workspace member (it path-depends on nft_core under programs/*), so it
    # can only be built with the whole workspace as source — which the root
    # flake does via `self`. Reference the root flake here and pull nft_ffi
    # from it, so this module builds standalone (module_path=modules/nft)
    # under the release CI's `nix build .#lgx-portable`.
    lez_programs.url = "path:../..";
  };

  outputs = inputs@{ logos-module-builder, lez_programs, ... }:
    logos-module-builder.lib.mkLogosModule {
      src = ./.;
      configFile = ./metadata.json;
      flakeInputs = inputs;
      externalLibInputs = {
        nft_ffi = { input = lez_programs; packages.default = "nft_ffi"; };
      };
      # Keeps the module's own test suite buildable from this flake too, like
      # the repo-root flake's nftModuleOutputs, except that the root passes
      # mockCLibs = [ ] (its adapter suite scripts nft_ffi in tests/mocks).
      tests = {
        dir = ./tests;
        mockCLibs = [ "nft_ffi" ];
      };
    };
}
