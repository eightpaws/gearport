{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.programs.gearport;
in
{
  options.programs.gearport = {
    enable = lib.mkEnableOption "Gearport, a local-first Logitech device manager";

    package = lib.mkPackageOption pkgs "gearport" { };

    launchAtLogin = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Whether to start the Gearport agent with graphical sessions.";
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ];
    services.udev.packages = [ cfg.package ];

    systemd.user.services.gearport-agent = {
      description = "Gearport background agent";
      wantedBy = lib.optionals cfg.launchAtLogin [ "graphical-session.target" ];
      after = [ "graphical-session.target" ];
      partOf = lib.optionals cfg.launchAtLogin [ "graphical-session.target" ];

      serviceConfig = {
        ExecStart = lib.getExe' cfg.package "gearport-agent";
        Restart = "on-failure";
        RestartSec = 5;
      };
    };
  };
}
