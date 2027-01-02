# MariaDB for what needs MySQL: on a local socket, without a password. The system
# says who is asking, and each user is let into its own database only.
{ config, lib, pkgs, ... }:
let
  own = config.services.nidril.mariadb;
  state = "/var/lib/nidril-mariadb";
  socket = "/run/mysqld/mysqld.sock";
  reserved = [ "mysql" "sys" "test" "information_schema" "performance_schema" ];
  # In a grant, an underscore stands for any character.
  exactly = builtins.replaceStrings [ "_" ] [ "\\_" ];
  client = "${config.services.mysql.package}/bin/mariadb";

  access = pkgs.writeShellScript "nidril-mariadb-access" ''
    set -euo pipefail
    export PATH=${lib.makeBinPath [ pkgs.coreutils pkgs.gnugrep ]}
    sql() { ${client} --no-defaults --socket=${socket} -N -r -e "$1"; }
    touch ${state}/users
    ${lib.concatMapStrings (name: ''
      sql 'create database if not exists `${name}` character set utf8mb4'
    '') own.databases}
    let_in() {
      if ! grep -qx "$1" ${state}/users; then
        [ -z "$(sql "select 1 from mysql.user where User = '$1'")" ] || { echo "$1 is a user this host did not make" >&2; exit 1; }
        echo "$1" >>${state}/users
      fi
      sql "create user if not exists '$1'@localhost identified via unix_socket"
      # A restore stopped by a cut leaves it locked.
      sql "alter user '$1'@localhost account unlock"
      sql "select Db from mysql.db where User = '$1' and Host = 'localhost'" | while IFS= read -r db; do
        [ "$db" = "$2" ] || sql "revoke all privileges on \`$db\`.* from '$1'@localhost"
      done
      sql "grant all privileges on \`$2\`.* to '$1'@localhost"
    }
    ${lib.concatStrings (lib.mapAttrsToList (user: database: ''
      let_in ${user} ${lib.escapeShellArg (exactly database)}
    '') own.access)}
    wanted=" ${lib.concatStringsSep " " (lib.attrNames own.access)} "
    while read -r user; do
      if [[ "$wanted" == *" $user "* ]]; then echo "$user"; else sql "drop user if exists '$user'@localhost"; fi
    done <${state}/users >${state}/users.next
    mv ${state}/users.next ${state}/users
  '';
in
{
  options.services.nidril.mariadb = {
    databases = lib.mkOption {
      type = lib.types.listOf (lib.types.strMatching "[a-z][a-z0-9_]{0,62}");
      default = [ ];
      description = "MariaDB databases, in the backups, reached by the local socket by the applications they are given to.";
    };
    socket = lib.mkOption { type = lib.types.str; default = socket; internal = true; readOnly = true; description = "Where it listens."; };
    access = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      default = { };
      internal = true;
      description = "The one database each user of the system is let into.";
    };
  };

  config = lib.mkIf (own.databases != [ ]) {
    assertions = [
      {
        assertion = lib.mutuallyExclusive own.databases reserved;
        message = "services.nidril.mariadb.databases: ${lib.concatStringsSep ", " reserved} are names of MariaDB itself.";
      }
      {
        assertion = lib.all (one: lib.elem one own.databases) (lib.attrValues own.access);
        message = "services.nidril.mariadb.access: a database is not one of services.nidril.mariadb.databases.";
      }
    ];
    services.mysql = {
      enable = true;
      package = lib.mkDefault pkgs.mariadb;
      settings.mysqld.skip-networking = true;
    };
    systemd.services.nidril-mariadb-access = {
      description = "Let each application into its MariaDB database";
      wantedBy = [ "multi-user.target" ];
      requires = [ "mysql.service" ];
      after = [ "mysql.service" ];
      partOf = [ "mysql.service" ];
      serviceConfig = { Type = "oneshot"; RemainAfterExit = true; ExecStart = access; StateDirectory = baseNameOf state; StateDirectoryMode = "0700"; };
    };
    services.nidril.backup.dumps = lib.listToAttrs (map (name: {
      name = "mariadb-${name}";
      value = lib.mkDefault "${config.services.mysql.package}/bin/mariadb-dump --no-defaults --socket=${socket} --single-transaction --routines --triggers --events ${name}";
    }) own.databases);
  };
}
