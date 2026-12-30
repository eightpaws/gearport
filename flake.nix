# Deprecated alias for the Flake in packaging/. It keeps existing
# `github:AprilNEA/Gearport` inputs working while users move to
# `github:AprilNEA/Gearport?dir=packaging`; remove it in a later release.
#
# The alias declares nixpkgs only so `inputs.gearport.inputs.nixpkgs.follows`
# still reaches the package. It has no committed flake.lock (see .gitignore):
# packaging/flake.lock pins every other input. The relative path input needs
# Nix 2.26 or newer.
{
  description = "Deprecated alias for github:AprilNEA/Gearport?dir=packaging";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    gearport = {
      url = "path:./packaging";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { gearport, ... }:
    let
      moved = "the Gearport Flake moved: replace github:AprilNEA/Gearport with github:AprilNEA/Gearport?dir=packaging; the root alias will be removed in a later release";
    in
    builtins.warn moved gearport.outputs;
}
