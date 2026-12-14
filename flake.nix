{
  description = "Rust + LLVM 18 dev shell";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";

  outputs =
    { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      llvm = pkgs.llvmPackages_18;
    in
    {
      devShells.${system}.default = pkgs.mkShell {
        packages = [
          pkgs.rustc
          pkgs.cargo
          pkgs.rust-analyzer
          pkgs.clippy
          pkgs.rustfmt
          llvm.llvm
          llvm.clang
          pkgs.libffi
          pkgs.libxml2
          pkgs.zlib
          pkgs.ncurses
          pkgs.pkg-config
        ];

        # tells llvm-sys where llvm-config is
        LLVM_SYS_180_PREFIX = "${llvm.llvm.dev}";
      };
    };
}
